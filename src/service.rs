//! Embedding facade for host applications (ADR 0005).
//!
//! [`Murklet`] builds the complete service from a [`MurkletConfig`] and offers
//! the operations a host needs without running a separate proxy. The binary
//! uses the same constructor, so every deployment exercises this path. This
//! module and the types it names are the stable host surface under semantic versioning; other
//! modules are public for testing and inspection and may change in minor
//! releases.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::http::HeaderMap;
use axum::response::Response;
use tokio::task::JoinHandle;

use crate::application::{AppState, cleanup_all_caches, purge_source_entries};
use crate::cache::{CacheError, FsCache};
use crate::engine::{EngineError, WatermarkRegistry};
use crate::http::{HttpError, build_router, serve_load};
use crate::origin::{HttpOrigin, LocalFsOrigin, OriginError, S3Origin};
use crate::policy::{MurkletConfig, PolicyError};

/// Why [`Murklet::from_config`] could not build the service.
#[derive(Debug)]
pub enum BuildError {
    /// The configuration is invalid (presets, policies, signing, origins).
    Policy(PolicyError),
    /// An origin could not be initialised, for example a missing local root.
    Origin(OriginError),
    /// A cache directory could not be prepared.
    Cache(CacheError),
    /// A configured watermark could not be loaded.
    Watermark(EngineError),
}

impl fmt::Display for BuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Policy(err) => write!(formatter, "invalid configuration: {err}"),
            Self::Origin(err) => write!(formatter, "origin initialisation failed: {err}"),
            Self::Cache(err) => write!(formatter, "cache initialisation failed: {err}"),
            Self::Watermark(err) => write!(formatter, "watermark loading failed: {err}"),
        }
    }
}

impl std::error::Error for BuildError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Policy(err) => Some(err),
            Self::Origin(err) => Some(err),
            Self::Cache(err) => Some(err),
            Self::Watermark(err) => Some(err),
        }
    }
}

impl From<PolicyError> for BuildError {
    fn from(err: PolicyError) -> Self {
        Self::Policy(err)
    }
}

impl From<OriginError> for BuildError {
    fn from(err: OriginError) -> Self {
        Self::Origin(err)
    }
}

impl From<CacheError> for BuildError {
    fn from(err: CacheError) -> Self {
        Self::Cache(err)
    }
}

impl From<EngineError> for BuildError {
    fn from(err: EngineError) -> Self {
        Self::Watermark(err)
    }
}

/// Why a cache operation requested by the host failed.
#[derive(Debug)]
pub struct CacheOperationError(HttpError);

impl fmt::Display for CacheOperationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "cache operation failed: {:?}", self.0)
    }
}

impl std::error::Error for CacheOperationError {}

/// A configured Murklet service: origins, caches, policies, presets and limits.
///
/// Cloning is cheap and shares the same caches, coalescers and budgets.
#[derive(Clone)]
pub struct Murklet {
    state: Arc<AppState>,
    sweep: Option<SweepPlan>,
}

#[derive(Clone)]
struct SweepPlan {
    variants: Option<FsCache>,
    sources: Option<FsCache>,
    interval: Duration,
}

impl Murklet {
    /// Builds the service from a validated configuration.
    ///
    /// # Errors
    ///
    /// Returns a [`BuildError`] when the configuration, an origin, a cache
    /// directory or a watermark cannot be prepared.
    pub fn from_config(config: &MurkletConfig) -> Result<Self, BuildError> {
        let local_origin = if config.origins.local.enabled {
            Some(LocalFsOrigin::new(
                &config.origins.local.root,
                config.limits.max_input_bytes,
            )?)
        } else {
            None
        };
        let http_origin = config
            .http_origin_config()
            .map(HttpOrigin::new)
            .transpose()?;
        let s3_origin = config.s3_origin_config()?.map(S3Origin::new).transpose()?;

        let cache = FsCache::new(&config.cache.dir, config.cache.max_entry_bytes)?
            .with_max_total_bytes(config.cache.max_total_bytes)
            .with_ttl(config.cache.ttl_secs.map(Duration::from_secs));
        let source_cache = if config.cache.source.enabled {
            Some(
                FsCache::new(&config.cache.source.dir, config.limits.max_input_bytes)?
                    .with_max_total_bytes(config.cache.source.max_total_bytes)
                    .with_ttl(config.cache.source.ttl_secs.map(Duration::from_secs)),
            )
        } else {
            None
        };

        let sweep_variants =
            config.cache.max_total_bytes.is_some() || config.cache.ttl_secs.is_some();
        let sweep_sources = source_cache.is_some()
            && (config.cache.source.max_total_bytes.is_some()
                || config.cache.source.ttl_secs.is_some());
        let sweep = (sweep_variants || sweep_sources).then(|| SweepPlan {
            variants: sweep_variants.then(|| cache.clone()),
            sources: if sweep_sources {
                source_cache.clone()
            } else {
                None
            },
            interval: Duration::from_secs(config.cache.sweep_interval_secs),
        });

        let engine_limits = config.engine_limits();
        let watermarks = WatermarkRegistry::load_from_paths(&config.watermarks, &engine_limits)?;
        let mut state = AppState::from_parts(local_origin, http_origin, cache)
            .with_max_concurrent_transforms(config.limits.max_concurrent_transforms)
            .with_max_concurrent_fetches(config.limits.max_concurrent_fetches)
            .with_max_pending_transforms(config.limits.max_pending_transforms)
            .with_max_in_flight_source_bytes(config.limits.max_in_flight_source_bytes)
            .with_origin_policies(config.origin_policies()?);
        if let Some(s3) = s3_origin {
            state = state.with_s3_origin(s3);
        }
        if let Some(source_cache) = source_cache {
            state = state.with_source_cache(source_cache);
        }
        state.engine_limits = engine_limits;
        state.max_target_dimension = config.limits.max_target_dimension;
        state.transform_queue_timeout =
            Duration::from_secs(config.limits.transform_queue_timeout_secs);
        state.cache_control.clone_from(&config.server.cache_control);
        state.accept_negotiation = config.server.accept_negotiation;
        state.metrics_enabled = config.server.metrics_enabled;
        state.cleanup_token.clone_from(&config.server.cleanup_token);
        state.request_signer = config.request_signer()?;
        state.presets = config.preset_registry()?;
        state.watermarks = watermarks;
        state.diagnostic_headers = config.server.diagnostic_headers;

        Ok(Self {
            state: Arc::new(state),
            sweep,
        })
    }

    /// The HTTP routes of the standalone service (`/load`, `/healthz`,
    /// `/metrics` and the cache endpoints), for hosts that nest them.
    pub fn router(&self) -> Router {
        build_router(Arc::clone(&self.state))
    }

    /// Serves a variant for a raw `/load` query string such as
    /// `url=photos/a.jpg&preset=card&gravity=fp:0.3:0.6`.
    ///
    /// `headers` supplies `Accept` for format negotiation and `If-None-Match`
    /// for conditional requests. The response is the one the HTTP route
    /// returns: the image with `ETag`, `Cache-Control` and `Vary`, `304`,
    /// or an error status such as `400`, `404`, `413` or `503` with
    /// `Retry-After`. Hosts can return it unchanged.
    pub async fn load(&self, query: &str, headers: &HeaderMap) -> Response {
        serve_load(&self.state, query, headers).await
    }

    /// Removes every cached variant of one source, for example after the
    /// host replaces or deletes an original. Returns the number of removed
    /// cache files.
    ///
    /// # Errors
    ///
    /// Returns a [`CacheOperationError`] if the filesystem purge fails.
    pub async fn purge(&self, source: &str) -> Result<u64, CacheOperationError> {
        purge_source_entries(&self.state, source)
            .await
            .map_err(CacheOperationError)
    }

    /// Removes all cached variants and raw sources. Returns the number of
    /// removed cache files.
    ///
    /// # Errors
    ///
    /// Returns a [`CacheOperationError`] if the filesystem cleanup fails.
    pub async fn cleanup(&self) -> Result<u64, CacheOperationError> {
        cleanup_all_caches(&self.state)
            .await
            .map_err(CacheOperationError)
    }

    /// Names of the configured presets, so a host can check its own
    /// references at startup.
    pub fn preset_names(&self) -> impl Iterator<Item = &str> {
        self.state.presets.names()
    }

    /// Starts the periodic TTL and disk-budget eviction sweep when the
    /// configuration asks for one. Requires a Tokio runtime; abort the
    /// handle to stop it.
    #[must_use]
    pub fn spawn_eviction_sweep(&self) -> Option<JoinHandle<()>> {
        let plan = self.sweep.clone()?;
        Some(tokio::spawn(async move {
            let mut ticker = tokio::time::interval(plan.interval);
            loop {
                ticker.tick().await;
                if let Some(cache) = plan.variants.clone() {
                    run_eviction_sweep("variant", cache).await;
                }
                if let Some(cache) = plan.sources.clone() {
                    run_eviction_sweep("source", cache).await;
                }
            }
        }))
    }
}

async fn run_eviction_sweep(label: &'static str, cache: FsCache) {
    match tokio::task::spawn_blocking(move || cache.evict()).await {
        Ok(Ok(report)) => {
            if report.expired_removed > 0 || report.evicted_for_size > 0 {
                tracing::info!(
                    cache = label,
                    expired_removed = report.expired_removed,
                    evicted_for_size = report.evicted_for_size,
                    freed_bytes = report.freed_bytes,
                    remaining_entries = report.remaining_entries,
                    remaining_bytes = report.remaining_bytes,
                    "cache eviction sweep completed"
                );
            }
        }
        Ok(Err(err)) => {
            tracing::warn!(cache = label, error = %err, "cache eviction sweep failed");
        }
        Err(err) => {
            tracing::warn!(cache = label, error = %err, "cache eviction task panicked");
        }
    }
}
