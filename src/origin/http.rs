//! Hardened HTTP(S) origin adapter with allowlist enforcement, DNS pinning,
//! manual redirect validation, timeouts, and bounded streaming reads.

#[cfg(feature = "http-origin")]
use std::error::Error;
#[cfg(feature = "http-origin")]
use std::fmt;
#[cfg(feature = "http-origin")]
use std::net::SocketAddr;
#[cfg(feature = "http-origin")]
use std::sync::Arc;
use std::time::Duration;

#[cfg(feature = "http-origin")]
use reqwest::Client;
#[cfg(feature = "http-origin")]
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
#[cfg(feature = "http-origin")]
use reqwest::header::LOCATION;
#[cfg(feature = "http-origin")]
use reqwest::redirect::Policy;

#[cfg(feature = "http-origin")]
use crate::origin::budget::ByteReservation;
use crate::origin::error::OriginError;
#[cfg(feature = "http-origin")]
use crate::origin::local::FetchedImage;
use crate::origin::ssrf::HostAllowlist;
#[cfg(feature = "http-origin")]
use crate::origin::ssrf::{is_forbidden_ip, validate_remote_url};

/// Default total upstream HTTP fetch timeout (15 seconds).
pub const DEFAULT_FETCH_TIMEOUT: Duration = Duration::from_secs(15);

/// Default upstream TCP/TLS connect timeout (5 seconds).
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Default maximum HTTP redirect hops followed per fetch.
pub const DEFAULT_MAX_REDIRECTS: u8 = 5;

/// Configuration for [`HttpOrigin`].
#[derive(Debug, Clone)]
pub struct HttpOriginConfig {
    /// Explicit allowlist of trusted remote hosts (empty denies all hosts).
    pub allowlist: HostAllowlist,
    /// Maximum response body size in bytes.
    pub max_bytes: usize,
    /// Total timeout for a single upstream HTTP hop.
    pub timeout: Duration,
    /// Connect timeout for establishing a TCP/TLS connection.
    pub connect_timeout: Duration,
    /// Maximum number of HTTP redirects to follow (each hop is re-validated).
    pub max_redirects: u8,
    #[cfg(test)]
    #[cfg_attr(not(feature = "http-origin"), allow(dead_code))]
    allow_private_ips_for_testing: bool,
}

impl HttpOriginConfig {
    /// Creates an HTTP(S) origin configuration with secure baseline defaults.
    #[must_use]
    pub const fn new(allowlist: HostAllowlist, max_bytes: usize) -> Self {
        Self {
            allowlist,
            max_bytes,
            timeout: DEFAULT_FETCH_TIMEOUT,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            max_redirects: DEFAULT_MAX_REDIRECTS,
            #[cfg(test)]
            allow_private_ips_for_testing: false,
        }
    }
}

/// Marker error emitted by [`SafeDnsResolver`] when DNS resolves to a forbidden IP.
#[cfg(feature = "http-origin")]
#[derive(Debug)]
struct ForbiddenIpResolutionError;

#[cfg(feature = "http-origin")]
impl fmt::Display for ForbiddenIpResolutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("resolved IP address is forbidden by SSRF policy")
    }
}

#[cfg(feature = "http-origin")]
impl Error for ForbiddenIpResolutionError {}

/// DNS resolver that validates every resolved IP against SSRF rules and hands
/// the validated addresses directly to `reqwest` so no second lookup occurs.
#[cfg(feature = "http-origin")]
#[derive(Debug)]
struct SafeDnsResolver {
    enforce_ip_block: bool,
}

#[cfg(feature = "http-origin")]
impl Resolve for SafeDnsResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        let enforce_ip_block = self.enforce_ip_block;

        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await
                .map_err(|err| Box::new(err) as Box<dyn Error + Send + Sync>)?
                .collect();

            if addrs.is_empty() {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::AddrNotAvailable,
                    "DNS lookup returned no addresses",
                )) as Box<dyn Error + Send + Sync>);
            }

            if enforce_ip_block && addrs.iter().any(|addr| is_forbidden_ip(addr.ip())) {
                return Err(Box::new(ForbiddenIpResolutionError) as Box<dyn Error + Send + Sync>);
            }

            let iter: Addrs = Box::new(addrs.into_iter());
            Ok(iter)
        })
    }
}

/// Origin adapter fetching images over HTTP(S) from explicitly allowlisted hosts
/// with SSRF defences across DNS resolution and redirects.
#[cfg(feature = "http-origin")]
#[derive(Debug, Clone)]
pub struct HttpOrigin {
    client: Client,
    allowlist: HostAllowlist,
    max_bytes: usize,
    max_redirects: u8,
    enforce_ip_block: bool,
}

#[cfg(feature = "http-origin")]
impl HttpOrigin {
    /// Constructs a new HTTP(S) origin adapter with a pinned SSRF-safe DNS resolver
    /// and automatic redirects disabled.
    ///
    /// # Errors
    ///
    /// Returns [`OriginError::Io`] if the underlying HTTP client cannot be built.
    pub fn new(config: HttpOriginConfig) -> Result<Self, OriginError> {
        #[cfg(test)]
        let enforce_ip_block = !config.allow_private_ips_for_testing;
        #[cfg(not(test))]
        let enforce_ip_block = true;

        let resolver = Arc::new(SafeDnsResolver { enforce_ip_block });

        let client = Client::builder()
            .user_agent(concat!("murklet/", env!("CARGO_PKG_VERSION")))
            .redirect(Policy::none())
            .connect_timeout(config.connect_timeout)
            .timeout(config.timeout)
            .dns_resolver(resolver)
            .build()
            .map_err(|err| OriginError::Io(err.to_string()))?;

        Ok(Self {
            client,
            allowlist: config.allowlist,
            max_bytes: config.max_bytes,
            max_redirects: config.max_redirects,
            enforce_ip_block,
        })
    }

    /// Fetches image bytes from `raw_url` while enforcing allowlist, SSRF IP blocking,
    /// redirect validation, timeouts, and streaming byte limits.
    ///
    /// # Errors
    ///
    /// Returns a typed [`OriginError`] on policy violation, SSRF rejection, redirect limit,
    /// upstream non-200 status, timeout, or oversized response body.
    pub async fn fetch(&self, raw_url: &str) -> Result<FetchedImage, OriginError> {
        self.fetch_inner(raw_url, None).await
    }

    /// Fetches image bytes from `raw_url` while reserving memory against `reservation`
    /// *before* pre-allocating `Content-Length` or appending each streamed chunk.
    ///
    /// # Errors
    ///
    /// Returns [`OriginError::BudgetExhausted`] when the aggregate in-flight source memory
    /// budget is exhausted, or another [`OriginError`] on policy/SSRF/transport failure.
    pub async fn fetch_with_budget(
        &self,
        raw_url: &str,
        reservation: &mut ByteReservation,
    ) -> Result<FetchedImage, OriginError> {
        self.fetch_inner(raw_url, Some(reservation)).await
    }

    async fn fetch_inner(
        &self,
        raw_url: &str,
        mut reservation: Option<&mut ByteReservation>,
    ) -> Result<FetchedImage, OriginError> {
        let mut current_url = validate_remote_url(raw_url, &self.allowlist, self.enforce_ip_block)?;
        let mut redirects_followed: u8 = 0;

        loop {
            let mut response = self
                .client
                .get(current_url.clone())
                .send()
                .await
                .map_err(|err| map_reqwest_error(&err))?;

            let status = response.status();

            if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
                if redirects_followed >= self.max_redirects {
                    return Err(OriginError::TooManyRedirects {
                        max: self.max_redirects,
                    });
                }

                let location = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .ok_or_else(|| {
                        OriginError::InvalidPath(
                            "upstream redirect missing valid Location header".to_owned(),
                        )
                    })?;

                let next_url = current_url.join(location).map_err(|_| {
                    OriginError::InvalidPath("upstream redirect contained invalid URL".to_owned())
                })?;

                current_url =
                    validate_remote_url(next_url.as_str(), &self.allowlist, self.enforce_ip_block)?;
                redirects_followed += 1;
                continue;
            }

            if status.as_u16() != 200 {
                return Err(OriginError::UpstreamStatus(status.as_u16()));
            }

            if let Some(content_length) = response.content_length()
                && let Ok(len) = usize::try_from(content_length)
                && len > self.max_bytes
            {
                return Err(OriginError::PayloadTooLarge {
                    size: len,
                    max: self.max_bytes,
                });
            }

            let content_length = response
                .content_length()
                .and_then(|len| usize::try_from(len).ok());
            let initial_cap = content_length.unwrap_or(0).min(self.max_bytes);
            let mut streaming_gate = None;
            if let Some(res) = reservation.as_deref_mut() {
                if content_length.is_some() {
                    if initial_cap > 0 {
                        res.reserve_total(initial_cap).await?;
                    }
                } else {
                    streaming_gate = res.reserve_unknown_length_headroom(self.max_bytes).await?;
                }
            }
            let mut bytes = Vec::with_capacity(initial_cap);

            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|err| map_reqwest_error(&err))?
            {
                let new_len = bytes.len().saturating_add(chunk.len());
                if let Some(expected) = content_length
                    && new_len > expected
                {
                    return Err(OriginError::Io(
                        "upstream response body exceeded declared Content-Length".to_owned(),
                    ));
                }
                if new_len > self.max_bytes {
                    return Err(OriginError::PayloadTooLarge {
                        size: new_len,
                        max: self.max_bytes,
                    });
                }
                if let Some(res) = reservation.as_deref_mut() {
                    res.reserve_total(new_len).await?;
                }
                bytes.extend_from_slice(&chunk);
            }

            drop(streaming_gate);
            if let Some(expected) = content_length
                && bytes.len() != expected
            {
                return Err(OriginError::Io(
                    "upstream response body was truncated before declared Content-Length"
                        .to_owned(),
                ));
            }
            if let Some(res) = reservation.as_deref_mut() {
                res.shrink_to(bytes.len());
            }

            return Ok(FetchedImage { bytes });
        }
    }
}

/// Placeholder used when Murklet is built without the `http-origin` feature.
/// It cannot be constructed, so code that handles remote origins still
/// compiles and an enabled `[origins.http]` fails at startup instead.
#[cfg(not(feature = "http-origin"))]
#[derive(Debug, Clone)]
pub enum HttpOrigin {}

#[cfg(not(feature = "http-origin"))]
impl HttpOrigin {
    /// Always fails: this build has no HTTP(S) client.
    ///
    /// # Errors
    ///
    /// Returns [`OriginError::FeatureDisabled`].
    pub fn new(_config: HttpOriginConfig) -> Result<Self, OriginError> {
        Err(OriginError::FeatureDisabled("http-origin"))
    }

    /// Unreachable: no value of this type exists.
    ///
    /// # Errors
    ///
    /// Never returns.
    #[allow(clippy::unused_async)]
    pub async fn fetch_with_budget(
        &self,
        _raw_url: &str,
        _reservation: &mut crate::origin::budget::ByteReservation,
    ) -> Result<crate::origin::local::FetchedImage, OriginError> {
        match *self {}
    }
}

#[cfg(feature = "http-origin")]
fn map_reqwest_error(err: &reqwest::Error) -> OriginError {
    if err.is_timeout() {
        return OriginError::Timeout;
    }

    if contains_forbidden_ip_error(err) {
        return OriginError::ForbiddenIpAddress;
    }

    OriginError::Io("upstream HTTP request failed".to_owned())
}

#[cfg(feature = "http-origin")]
fn contains_forbidden_ip_error(err: &(dyn Error + 'static)) -> bool {
    let mut current = Some(err);
    while let Some(source) = current {
        if source.is::<ForbiddenIpResolutionError>() {
            return true;
        }
        current = source.source();
    }
    false
}

#[cfg(test)]
#[cfg(feature = "http-origin")]
mod tests {
    use axum::Router;
    use axum::http::StatusCode;
    use axum::response::Redirect;
    use axum::routing::get;
    use tokio::net::TcpListener;

    use super::*;

    async fn spawn_test_server(router: Router) -> std::net::SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        addr
    }

    fn local_test_origin(max_bytes: usize, max_redirects: u8) -> HttpOrigin {
        let mut cfg = HttpOriginConfig::new(HostAllowlist::new(["127.0.0.1"]), max_bytes);
        cfg.max_redirects = max_redirects;
        cfg.allow_private_ips_for_testing = true;
        HttpOrigin::new(cfg).unwrap()
    }

    #[tokio::test]
    async fn blocks_loopback_and_disallowed_hosts_by_default() {
        let cfg = HttpOriginConfig::new(HostAllowlist::new(["127.0.0.1", "localhost"]), 1024);
        let origin = HttpOrigin::new(cfg).unwrap();

        assert_eq!(
            origin.fetch("http://127.0.0.1:9/secret.png").await,
            Err(OriginError::ForbiddenIpAddress)
        );
        assert_eq!(
            origin.fetch("https://untrusted.example.com/a.png").await,
            Err(OriginError::HostNotAllowed)
        );
    }

    #[tokio::test]
    async fn fetches_valid_image_and_enforces_streaming_size_limit() {
        let router = Router::new()
            .route(
                "/ok.png",
                get(|| async { (StatusCode::OK, b"png-bytes".as_slice()) }),
            )
            .route(
                "/large.png",
                get(|| async { (StatusCode::OK, vec![9_u8; 256]) }),
            )
            .route("/missing.png", get(|| async { StatusCode::NOT_FOUND }));

        let addr = spawn_test_server(router).await;
        let origin = local_test_origin(64, 3);

        let ok = origin
            .fetch(&format!("http://{addr}/ok.png"))
            .await
            .unwrap();
        assert_eq!(ok.bytes, b"png-bytes");

        assert_eq!(
            origin.fetch(&format!("http://{addr}/large.png")).await,
            Err(OriginError::PayloadTooLarge { size: 256, max: 64 })
        );

        assert_eq!(
            origin.fetch(&format!("http://{addr}/missing.png")).await,
            Err(OriginError::UpstreamStatus(404))
        );
    }

    #[tokio::test]
    async fn validates_each_redirect_hop_and_caps_redirect_count() {
        let router = Router::new()
            .route("/hop1", get(|| async { Redirect::temporary("/final") }))
            .route("/final", get(|| async { (StatusCode::OK, "final-bytes") }))
            .route(
                "/evil-redirect",
                get(|| async { Redirect::temporary("https://evil.example.com/secret") }),
            )
            .route("/loop", get(|| async { Redirect::temporary("/loop") }));

        let addr = spawn_test_server(router).await;
        let origin = local_test_origin(1024, 2);

        // Allowed relative redirect succeeds.
        let redirected = origin.fetch(&format!("http://{addr}/hop1")).await.unwrap();
        assert_eq!(redirected.bytes, b"final-bytes");

        // Redirect to disallowed host is rejected before connecting.
        assert_eq!(
            origin.fetch(&format!("http://{addr}/evil-redirect")).await,
            Err(OriginError::HostNotAllowed)
        );

        // Redirect loop hits max_redirects cleanly.
        assert_eq!(
            origin.fetch(&format!("http://{addr}/loop")).await,
            Err(OriginError::TooManyRedirects { max: 2 })
        );
    }

    #[tokio::test]
    async fn fetch_with_budget_aborts_streaming_http_response_before_buffering_over_budget() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::AsyncWriteExt;

        // Raw chunked HTTP/1.1 server with no Content-Length streaming 8 KiB in 2 KiB chunks.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut req_buf = [0u8; 512];
                let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut req_buf).await;
                let headers =
                    "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
                if socket.write_all(headers.as_bytes()).await.is_err() {
                    return;
                }
                let chunk_payload = vec![b'A'; 2048];
                for _ in 0..4 {
                    let header = format!("{:x}\r\n", chunk_payload.len());
                    if socket.write_all(header.as_bytes()).await.is_err()
                        || socket.write_all(&chunk_payload).await.is_err()
                        || socket.write_all(b"\r\n").await.is_err()
                    {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                let _ = socket.write_all(b"0\r\n\r\n").await;
            }
        });

        let origin = local_test_origin(64 * 1024, 2);
        let live_bytes = Arc::new(AtomicUsize::new(0));
        // Tight 4 KiB budget: 8 KiB chunked stream must abort mid-stream with BudgetExhausted.
        let budget = crate::origin::ByteBudget::new(4096, Arc::clone(&live_bytes));
        let mut reservation = budget.begin(Duration::from_millis(50));

        let err = origin
            .fetch_with_budget(&format!("http://{addr}/stream.bin"), &mut reservation)
            .await
            .unwrap_err();
        assert_eq!(err, OriginError::BudgetExhausted);

        drop(reservation);
        assert_eq!(live_bytes.load(Ordering::Relaxed), 0);
        assert_eq!(budget.semaphore().available_permits(), 4);
    }

    #[tokio::test]
    async fn concurrent_chunked_streams_do_not_deadlock_tight_byte_budget() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::AsyncWriteExt;

        // Spawn a chunked HTTP/1.1 server serving 3 KiB (2 KiB + 1 KiB) with a mid-stream pause.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            for _ in 0..2 {
                if let Ok((mut socket, _)) = listener.accept().await {
                    tokio::spawn(async move {
                        let mut req_buf = [0u8; 512];
                        let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut req_buf).await;
                        let headers = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
                        if socket.write_all(headers.as_bytes()).await.is_err() {
                            return;
                        }
                        for size in [2048usize, 1024usize] {
                            let chunk = vec![b'B'; size];
                            let header = format!("{size:x}\r\n");
                            if socket.write_all(header.as_bytes()).await.is_err()
                                || socket.write_all(&chunk).await.is_err()
                                || socket.write_all(b"\r\n").await.is_err()
                            {
                                return;
                            }
                            tokio::time::sleep(Duration::from_millis(15)).await;
                        }
                        let _ = socket.write_all(b"0\r\n\r\n").await;
                    });
                }
            }
        });

        let origin = Arc::new(local_test_origin(64 * 1024, 2));
        let live_bytes = Arc::new(AtomicUsize::new(0));
        // Tight 4 KiB budget for two concurrent 3 KiB chunked streams: without deadlock
        // prevention, each would hold 2 KiB and block waiting for the other until timeout.
        let budget = crate::origin::ByteBudget::new(4096, Arc::clone(&live_bytes));

        let mut handles = Vec::new();
        for idx in 0..2 {
            let origin = Arc::clone(&origin);
            let budget = budget.clone();
            handles.push(tokio::spawn(async move {
                let mut res = budget.begin(Duration::from_millis(500));
                let fetched = origin
                    .fetch_with_budget(&format!("http://{addr}/stream-{idx}.bin"), &mut res)
                    .await?;
                Ok::<usize, OriginError>(fetched.bytes.len())
            }));
        }

        for handle in handles {
            let len = handle.await.unwrap().unwrap();
            assert_eq!(len, 3072);
        }
        assert_eq!(live_bytes.load(Ordering::Relaxed), 0);
        assert_eq!(budget.semaphore().available_permits(), 4);
    }

    #[tokio::test]
    async fn slow_chunked_streams_release_streaming_gate_on_timeout_and_let_others_complete() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::AsyncWriteExt;

        // Raw chunked HTTP/1.1 server: `/tarpit` stalls after 1 KiB; `/slow-*` delivers 3 KiB.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            for _ in 0..3 {
                if let Ok((mut socket, _)) = listener.accept().await {
                    tokio::spawn(async move {
                        let mut req_buf = [0u8; 512];
                        let n = tokio::io::AsyncReadExt::read(&mut socket, &mut req_buf)
                            .await
                            .unwrap_or(0);
                        let req_head = String::from_utf8_lossy(&req_buf[..n]);
                        let is_tarpit = req_head.contains("/tarpit");
                        let headers = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
                        if socket.write_all(headers.as_bytes()).await.is_err() {
                            return;
                        }
                        if is_tarpit {
                            let chunk = vec![b'T'; 1024];
                            let _ = socket.write_all(b"400\r\n").await;
                            let _ = socket.write_all(&chunk).await;
                            let _ = socket.write_all(b"\r\n").await;
                            tokio::time::sleep(Duration::from_secs(2)).await;
                        } else {
                            for size in [2048usize, 1024usize] {
                                let chunk = vec![b'S'; size];
                                let header = format!("{size:x}\r\n");
                                if socket.write_all(header.as_bytes()).await.is_err()
                                    || socket.write_all(&chunk).await.is_err()
                                    || socket.write_all(b"\r\n").await.is_err()
                                {
                                    return;
                                }
                                tokio::time::sleep(Duration::from_millis(10)).await;
                            }
                            let _ = socket.write_all(b"0\r\n\r\n").await;
                        }
                    });
                }
            }
        });

        let mut cfg = HttpOriginConfig::new(HostAllowlist::new(["127.0.0.1"]), 64 * 1024);
        cfg.timeout = Duration::from_millis(120);
        cfg.allow_private_ips_for_testing = true;
        let origin = Arc::new(HttpOrigin::new(cfg).unwrap());

        let live_bytes = Arc::new(AtomicUsize::new(0));
        let budget = crate::origin::ByteBudget::new(4096, Arc::clone(&live_bytes));

        let tarpit = {
            let origin = Arc::clone(&origin);
            let budget = budget.clone();
            tokio::spawn(async move {
                let mut res = budget.begin(Duration::from_millis(800));
                origin
                    .fetch_with_budget(&format!("http://{addr}/tarpit"), &mut res)
                    .await
            })
        };
        tokio::time::sleep(Duration::from_millis(15)).await;

        let mut healthy = Vec::new();
        for idx in 0..2 {
            let origin = Arc::clone(&origin);
            let budget = budget.clone();
            healthy.push(tokio::spawn(async move {
                let mut res = budget.begin(Duration::from_millis(800));
                origin
                    .fetch_with_budget(&format!("http://{addr}/slow-{idx}"), &mut res)
                    .await
            }));
        }

        assert_eq!(tarpit.await.unwrap(), Err(OriginError::Timeout));
        for handle in healthy {
            let fetched = handle.await.unwrap().unwrap();
            assert_eq!(fetched.bytes.len(), 3072);
        }
        assert_eq!(live_bytes.load(Ordering::Relaxed), 0);
        assert_eq!(budget.semaphore().available_permits(), 4);
    }

    #[tokio::test]
    async fn rejects_truncated_http_response_shorter_than_content_length() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::AsyncWriteExt;

        // Raw HTTP/1.1 server declaring Content-Length: 4096 but closing after 1024 bytes.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut req_buf = [0u8; 512];
                let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut req_buf).await;
                let headers =
                    "HTTP/1.1 200 OK\r\nContent-Length: 4096\r\nConnection: close\r\n\r\n";
                let _ = socket.write_all(headers.as_bytes()).await;
                let _ = socket.write_all(&vec![b'X'; 1024]).await;
                let _ = socket.shutdown().await;
            }
        });

        let origin = local_test_origin(64 * 1024, 2);
        let live_bytes = Arc::new(AtomicUsize::new(0));
        let budget = crate::origin::ByteBudget::new(8192, Arc::clone(&live_bytes));
        let mut reservation = budget.begin(Duration::from_millis(200));

        let err = origin
            .fetch_with_budget(&format!("http://{addr}/truncated.png"), &mut reservation)
            .await
            .unwrap_err();
        assert!(matches!(err, OriginError::Io(_)));

        drop(reservation);
        assert_eq!(live_bytes.load(Ordering::Relaxed), 0);
        assert_eq!(budget.semaphore().available_permits(), 8);
    }
}
