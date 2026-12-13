# Changelog

All notable changes to Murklet are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.10.0] - 2026-12-13

### Added

- **Embedding facade (`src/service.rs`, `tests/embedding.rs`, ADR 0005):** `Murklet::from_config` builds the complete service; `load` serves a raw `/load` query with request headers and returns the route's response, including `304` and `503` with `Retry-After`; `purge`, `cleanup`, `preset_names`, `router` and `spawn_eviction_sweep` cover the other host needs. The binary now uses the same constructor. The facade and the types it names are the stable host surface; other modules may change in minor releases.
- **`PresetRegistry::names`:** lists configured preset names.
- **Cargo features (`Cargo.toml`, ADR 0005):** `cli`, `http-origin`, `s3` and `avif`, all on by default. `--no-default-features` builds a local-only library without `reqwest`, `rav1e` or `tracing-subscriber`. Disabled origins fail at startup with `OriginError::FeatureDisabled` (`501` if reached), AVIF requests return `415`, and negotiation skips AVIF. Metrics stay unconditional because they add no dependencies. CI lints and tests the minimal, CLI-only and full sets, and `task check:features` runs them locally.

### Changed

- **Router (`src/http/router.rs`):** `GET /load` delegates to the new `http::serve_load`, so the route and embedding hosts share one code path. Malformed query strings still return `400`.

## [0.9.7] - 2026-11-22

### Added

- **Dual licence (`LICENSE-MIT`, `LICENSE-APACHE`, `Cargo.toml`, `README.md`):** Murklet is now dual-licensed under `MIT OR Apache-2.0`.
- **Docker Hub release pipeline (`.github/workflows/docker-publish.yml`, `Dockerfile`, `.dockerignore`):** Automated multi-arch (`linux/amd64`, `linux/arm64`) Docker Hub builds on `v*.*.*` tags with SemVer tagging, OCI labels, BuildKit provenance/SBOM attestations, bundled licence files, and automatic Docker Hub description sync.
- **Operations guide (`docs/operations.md`) and documentation index (`docs/README.md`):** Container usage, `503` reasons mapped to the limit to tune, memory sizing, cache and purge contract, and a metrics reference.
- **Reproducible live benchmark harness (`scripts/bench/live_pressure.py`, `task bench:live`):** The RSS/CPU/latency measurements in `docs/benchmarks.md` can now be regenerated from the repository (`standard` and `heavy` profiles).
- **Example policy test suite (`policy-tests.example.toml`):** Replaces a README reference to a file that did not exist.
- **Developer tasks:** `task doc`, `task build`, `task clean`, `task docker:run`; `task check` now includes rustdoc.
- **CI:** rustdoc build with warnings denied, plus validation of `murklet.example.toml` and `policy-tests.example.toml`.

### Changed

- **README:** Condensed the project-status paragraph, removed per-release version pins that went stale, and linked the new guides.
- **Dockerfile:** The bundled configuration now binds `0.0.0.0:9876` so a published container port is reachable (the example file binds loopback).

### Fixed

- **Minimum supported Rust version (`Cargo.toml`, `Dockerfile`, `README.md`):** The code uses `let` chains, which require Rust 1.88, but `1.85` was declared and used as the container builder image. The declared MSRV and builder image are now `1.88`.
- **Container image build (`Dockerfile`):** The dependency-cache layer failed because `Cargo.toml` declares `[[bench]]` targets whose files were not present. Empty stubs are now created for that layer and kept for the final build, so the image builds again.
- **Broken rustdoc links (`src/http/metrics.rs`):** Public guard documentation linked to private metrics fields.

## [0.9.6] - 2026-11-22

### Fixed

- **Truncated `Content-Length` detection (`src/origin/http.rs`, `src/origin/s3.rs`):** Explicitly verify `bytes.len() == expected` after streaming completes when `Content-Length` is declared, returning `OriginError::Io` on truncated responses and covering the path with a deterministic raw-socket HTTP truncation test.

### Documentation

- **Heavy 12 MP RSS benchmarks and realistic sizing guidance (`docs/benchmarks.md`):** Added `4000×3000` (12 MP) filter + watermark + JPEG/AVIF RSS/CPU/latency measurements (peaking at `269.3 MiB` JPEG and `375.0 MiB` AVIF at 4 concurrent transforms) and replaced the simple source-budget multiplier with separate raw-source, decoded-pixel/encoder, and allocator-retention sizing guidance.

## [0.9.5] - 2026-11-22

### Fixed

- **Strict `Content-Length` upper-bound enforcement (`src/origin/http.rs`, `src/origin/s3.rs`):** Reject responses whose streamed body exceeds their declared `Content-Length` as an upstream protocol error before requesting any additional `ByteBudget` permits, closing the last edge case where known-length responses could trigger incremental reservation growth.
- **Slow-origin streaming-gate recovery test (`src/origin/http.rs`):** Added a multi-stream test verifying that a stalling/timing-out chunked upstream releases the streaming gate and byte permits cleanly so concurrent slow chunked streams complete without deadlock.

## [0.9.4] - 2026-11-22

### Added

- **Singleflight cancellation + purge interaction tests (`src/cache/coalesce.rs`, `src/http/router.rs`):** Added deterministic tests verifying that aborting a singleflight leader hands leadership cleanly to a waiting follower, that a concurrent `POST /cache/purge` prevents pre-purge flights from writing stale entries to disk, and that all permits and in-flight gauges return to zero.

### Changed

- **Clarified source byte budget vs process RSS (`docs/adr/0004-resource-isolation-and-invalidation-semantics.md`, `murklet.example.toml`, `README.md`):** Documented explicitly that `limits.max_in_flight_source_bytes` bounds raw in-flight source payloads only (not total process RSS), while decoded pixel and transform working memory is bounded separately by `max_concurrent_transforms`, `max_decoded_pixels`, and `max_target_dimension`.

## [0.9.3] - 2026-11-22

### Fixed

- **Deadlock-free unknown-length streaming byte budget (`src/origin/budget.rs`, `src/origin/http.rs`, `src/origin/s3.rs`):** Added `ByteReservation::reserve_unknown_length_headroom` and `ByteReservation::shrink_to`. Chunked/unknown-length responses now reserve `max_bytes` atomically upfront and shrink to actual length on completion when `max_bytes` fits within the budget, or serialise incremental growth behind a single streaming gate when the budget is tighter than `max_bytes`, preventing concurrent partial holders from deadlocking until timeout.

## [0.9.2] - 2026-11-22

### Fixed

- **Pre-allocation byte budget on raw source-cache hits (`src/cache/fs.rs`, `src/cache/error.rs`, `src/application/load.rs`):** Added `FsCache::get_raw_with_budget` and `CacheError::BudgetExhausted` so `[cache.source]` hits reserve against `limits.max_in_flight_source_bytes` *before* allocating payload buffers rather than after reading the entire file into memory. Budget exhaustion returns `503 Retry-After` (`reason="byte_budget"`) instead of falling back to origin.

## [0.9.1] - 2026-11-22

### Added

- **Streaming budget & cancellation stress tests (`src/origin/http.rs`, `tests/pressure_stress.rs`, `docs/adr/0004-resource-isolation-and-invalidation-semantics.md`):** Added a chunked slow-HTTP origin test verifying mid-stream `OriginError::BudgetExhausted` rejection and zero leaked bytes, added a mixed cancellation/overload stress test confirming all `murklet_in_flight_*` gauges settle cleanly to `0`, and updated ADR 0004 with the incremental streaming budget, `spawn_blocking` permit binding, and explicit invalidation contract.

## [0.9.0] - 2026-11-22

### Changed

- **Pre-allocation and incremental streaming memory budget (`src/origin/budget.rs`, `src/origin/{local,http,s3}.rs`, `src/application/load.rs`):** Enforced `limits.max_in_flight_source_bytes` *before* allocating payload buffers or appending streamed HTTP/S3/local chunks via `ByteBudget` and RAII `ByteReservation` (updating `murklet_in_flight_source_bytes` live during streaming and returning `503 Retry-After` with `reason="byte_budget"` mid-stream when exhausted). Coalesced remote fetches share a single `Arc<ReservedSource>` so physical buffers are accounted once until the last consumer finishes transforming.

## [0.8.4] - 2026-11-22

### Fixed

- **Cancellation-safe permit and gauge lifetimes (`src/application/load.rs`):** Moved `pending_permit`, `transform_permit`, `byte_permit`, and their RAII metric guards into the `spawn_blocking` closure so client disconnects mid-transform cannot release concurrency or memory slots while CPU-bound encoding is still running. Raw source bytes and their memory permits are released immediately after transformation completes.
- **Accurate transform duration histogram (`src/application/load.rs`, `src/http/metrics.rs`):** Scoped `murklet_transform_duration_seconds` to CPU-bound decoding, transformation, and encoding inside `spawn_blocking` rather than including origin fetch and queue wait time.

## [0.8.3] - 2026-11-22

### Added

- **Architecture decision record (`docs/adr/0004-resource-isolation-and-invalidation-semantics.md`):** Documented the four-stage backpressure model (`max_pending_transforms`, `max_concurrent_fetches`, `max_in_flight_source_bytes`, `max_concurrent_transforms`), linearisable in-memory invalidation epochs (`InvalidationTracker`) including their single-instance scope, and cache-error observability guarantees.

## [0.8.2] - 2026-11-22

### Added

- **Deterministic boundary fuzz tests (`tests/boundary_fuzz.rs`):** Added reproducible adversarial and mutated-input test suites covering HTTP query parsing, `Accept` header negotiation, SSRF URL/IP bypass attempts, truncated PNG/JPEG streams, random payloads, and crafted 65535×65535 PNG/GIF decompression-bomb headers.

## [0.8.1] - 2026-11-22

### Added

- **Reproducible pressure and concurrency stress tests (`tests/pressure_stress.rs`, `Taskfile.yml`):** Added an integration stress suite (`task stress`) verifying 64x cache-stampede request coalescing into a single transform, predictable `503 Retry-After` load shedding with zero leaked in-flight gauges under tight pending/memory ceilings, and continuous `POST /cache/purge` under concurrent read load without stale variant resurrection.

## [0.8.0] - 2026-11-22

### Added

- **Backpressure rejection counters and in-flight resource gauges (`src/http/metrics.rs`, `src/application/load.rs`):** Exposed `murklet_backpressure_rejections_total{reason="pending_queue|fetch_timeout|byte_budget|transform_timeout"}` alongside RAII-tracked `murklet_in_flight_fetches` and `murklet_in_flight_source_bytes` gauges on `GET /metrics` so operators can distinguish which resource limit triggered `503 Service Unavailable`.

## [0.7.3] - 2026-11-22

### Added

- **Filesystem cache eviction benchmarks (`benches/cache_evict.rs`):** Added reproducible Criterion benchmarks measuring `FsCache::evict` traversal and oldest-`mtime` disk-budget eviction across sharded source-bucketed cache trees (`1,000` and `10,000` entries by default, plus `100,000` via `MURKLET_BENCH_LARGE=1`) to inform future cache indexing decisions with real measurements.

## [0.7.2] - 2026-11-22

### Changed

- **Application orchestration extracted from HTTP router (`src/application/load.rs`, `src/http/router.rs`):** Moved policy resolution, cache lookup, singleflight coalescing, resource-isolation guards, origin fetching, image transformation, and cache invalidation orchestration out of `src/http/router.rs` into `src/application/load.rs`. `src/http/router.rs` now handles HTTP transport concerns only (routing, authentication checks, `ETag`/`If-None-Match`, diagnostic headers, and response formatting) while re-exporting `AppState` for backwards compatibility.

## [0.7.1] - 2026-11-22

### Fixed

- **Linearisable cache invalidation against in-flight writes (`src/cache/invalidation.rs`, `src/http/router.rs`):** Added an RAII `InvalidationTracker` (`FlightToken` + shared/exclusive I/O gate) so `POST /cache/purge` and `POST /cache/cleanup` advance per-source or global generation epochs and prevent concurrent in-flight fetch/transform requests from repopulating stale variant or raw-source entries on disk after invalidation.

## [0.7.0] - 2026-11-22

### Added

- **Bounded fetch concurrency, pending queue, and in-flight source memory budget (`src/policy/config.rs`, `src/http/router.rs`, `src/main.rs`):** Added `limits.max_concurrent_fetches` (default `32`), `limits.max_pending_transforms` (default `64`, shedding excess cache-miss load with `503 Retry-After` before touching any origin), and `limits.max_in_flight_source_bytes` (default `256 MiB`, bounding aggregate raw source bytes held in memory while waiting for or executing image transformations).

## [0.6.1] - 2026-11-22

### Fixed

- **Cache read and write error observability (`src/http/metrics.rs`, `src/http/router.rs`):** Stopped silently treating filesystem cache read/write errors (`FsCache::get`, `FsCache::put`, `FsCache::get_raw`, `FsCache::put_raw`) as ordinary cache misses. Requests still degrade gracefully to origin, while emitting structured `tracing::warn!` logs and incrementing the low-cardinality Prometheus counter `murklet_cache_errors_total{cache="variant|source",op="read|write"}`.

## [0.6.0] - 2026-11-21

### Added

- **Per-origin policies (`src/policy/origin_policy.rs`, `src/http/router.rs`, `src/http/explain.rs`):** Added declarative `[origins.<kind>.policy]` tables supporting `presets_only`, `allowed_presets`, `allowed_formats` (intersected with `Accept` negotiation), `max_target_dimension`, `default_watermark`, and per-origin `cache_control` overrides per ADR 0003.
- **Selective per-source cache purge (`src/cache/fs.rs`, `src/http/router.rs`):** Updated `FsCache` to a source-bucketed layout (`<shard>/<source_digest>/<variant_key>.<ext>`) and added `POST /cache/purge?url=<source>` (plus `?url=<source>` on `POST /cache/cleanup`) for $O(1)$ per-source variant and raw-source cache invalidation.
- **Offline policy test runner (`src/http/policy_test.rs`, `src/main.rs`):** Added `murklet test-policy <suite.toml> [config.toml]` to evaluate declarative TOML `[[case]]` assertions (`expect = "allow" | "deny"`, origin, preset, format, dimensions, watermark, `vary_accept`, and `reason_contains`) in CI without starting the server.

## [0.5.0] - 2026-11-21

### Added

- **Creative post-resize filters (`src/domain/filters.rs`, `src/engine/pipeline.rs`):** Added `duotone` (`<dark_hex>:<light_hex>`), `posterize` (`2..=16`), `threshold` (`0..=255`), `pixelate` (`2..=64`), and `vignette` (`0..=100`) in Murklet's fixed canonical pipeline order, wired into `[presets.*]` and `murklet explain`.
- **Policy-controlled watermarks (`src/domain/watermark.rs`, `src/engine/watermark.rs`, `src/policy/config.rs`):** Added declarative `[watermarks]` mapping validated logical names to local image files loaded and decoded once at startup under `EngineLimits` (zero runtime I/O, zero SSRF or path traversal), with `wm`/`watermark`, `wm_pos` (with 2% edge margin for non-centred anchors), `wm_opacity` (`1..=100`), and `wm_scale` (`5..=100`) query and preset parameters and SIMD `fast_image_resize` + Porter-Duff `source-over` compositing.
- **Production hardening (`src/cache/fs.rs`, `src/http/router.rs`, `src/main.rs`):** Added optional raw-source cache (`[cache.source]`) for remote HTTP(S) and S3 origins, transform queue backpressure (`limits.transform_queue_timeout_secs` returning `503 Service Unavailable` with `Retry-After`), and the `murklet sign <url> [config]` CLI command.

## [0.4.0] - 2026-11-21

### Added

- **Pure-Rust S3-compatible origin (`src/origin/s3.rs`):** Added `S3Origin` with AWS Signature Version 4 (`SigV4`) signing, custom endpoint and path-style support (AWS S3, Cloudflare R2, MinIO, RustFS, Hetzner, etc.), optional object key prefix, environment-variable credential fallback (`AWS_ACCESS_KEY_ID` / `AWS_SECRET_ACCESS_KEY`), and `s3://` routing across `/load`, `/metrics`, and `murklet explain`.
- **Fit, crop, geometry, DPR, and alpha flattening (`src/domain/geometry.rs`, `src/engine/pipeline.rs`):** Added `fit` (`fill`, `contain`, `cover`, `scale-down`), `gravity` (9 anchor points plus focal point `fp:x:y`), clockwise `rotate` (`0`, `90`, `180`, `270`), `dpr` (`1.0..=3.0`), and `bg` RGB hex background flattening for alpha-bearing images encoded to JPEG.
- **Post-resize image filters & brand monochrome tint (`src/domain/filters.rs`, `src/engine/pipeline.rs`):** Added a fixed canonical post-resize filter pipeline supporting `flip` (`h`/`v`/`hv`), `brightness` (`-100..=100`), `contrast` (`-100..=100`), `saturation` (`-100..=100`), `hue` (`-360..=360`), `gamma` (`0.2..=5.0` via 256-byte LUT), `grayscale`/`greyscale`, `sepia` (`0..=100` or `true`/`false`), brand monochrome duotone `tint`/`mono`/`monochrome` (RGB hex `black -> base colour -> white` ramp preserving alpha), `invert`/`negative`, `blur` (`0.5..=20.0`), and `sharpen` (`0.5..=10.0`), all wired into `[presets.*]` and `murklet explain`.
- **Cache TTL & disk-budget eviction (`src/cache/fs.rs`, `src/policy/config.rs`, `src/main.rs`):** Added optional `cache.max_total_bytes`, `cache.ttl_secs`, and `cache.sweep_interval_secs` with lazy TTL expiry on reads, oldest-`mtime` eviction sweeps ignoring in-flight temp files, empty shard pruning, and a graceful background sweeper task.

## [0.3.0] - 2026-11-21

### Added

- **Structured logging & Prometheus metrics (`src/http/metrics.rs`):** Initialised `tracing-subscriber` with configurable `server.log_format` (`pretty` / `json`) and `RUST_LOG` filtering, and exposed lock-free, low-cardinality Prometheus metrics (`murklet_load_requests_total`, `murklet_transforms_total`, `murklet_in_flight_transforms`, `murklet_transform_duration_seconds`, `murklet_cache_cleanups_total`) at `GET /metrics` (controlled by `server.metrics_enabled`).
- **Declarative named presets (`src/policy/presets.rs`):** Added validated `[presets.<name>]` sections in `murklet.toml`, `?preset=<name>` support on `GET /load` with explicit query overrides, and shared canonical `CacheKey` identities between preset and equivalent explicit queries.
- **Policy inspection CLI (`src/http/explain.rs`):** Added `murklet explain [--accept <header>] <load-url-or-query> [config]` to evaluate signatures, origins, presets, limits, and canonical cache keys offline without starting the server.
- **SIMD resampling & benchmarks (`src/engine/pipeline.rs`, `benches/engine_resize.rs`):** Replaced `image`'s scalar resampler with SIMD-accelerated `fast_image_resize` (3-channel `Rgb8` for opaque images, 4-channel `Rgba8` for alpha images, exact kernel mappings) and added reproducible Criterion benchmarks via `task bench`.

## [0.2.0] - 2026-11-21

### Added

- **Pure-Rust AVIF output encoding (`src/engine`):** Enabled the pure-Rust `avif` feature (`ravif`/`rav1e`) in the `image` crate with speed preset `8` for on-demand HTTP delivery and quality (`1..=100`) support.
- **AVIF `Accept` negotiation (`src/http`):** Updated `negotiate_format` to prefer `AVIF > WebP > JPEG > PNG` when `server.accept_negotiation = true` and `f` is omitted.
- **Developer workflow (`Taskfile.yml`):** Added `Taskfile.yml` with `check`, `fmt`, `lint`, `test`, `config:check`, `dev`, `dev:release` (recommended for AVIF), `smoke` (healthz, MISS, HIT, `304`), and `docker:build`, and ignored local `murklet.toml` and `/assets/` in `.gitignore`.

## [0.1.0] - 2026-11-21

### Added

- **Domain layer (`src/domain`):** Validated transformation value types (`Dimension`, `ImageDimensions`, `TargetDimensions`, `Quality`, `OutputFormat`, `ResizeFilter`, `TransformSpec`) with overflow-safe proportional scaling and versioned canonical representations.
- **Pure-Rust image engine (`src/engine`):** Header-level dimension and decoded-pixel guards (decompression bomb defence), EXIF orientation handling, resampling, JPEG/PNG/WebP/GIF encoding, and configurable animated input fallback (`first_frame` / `passthrough`) per ADR 0001.
- **Origins (`src/origin`):**
  - Hardened local filesystem origin (`LocalFsOrigin`) with lexical traversal rejection, canonicalised symlink containment, open-handle regular-file checks, and bounded streaming reads.
  - Hardened HTTP(S) origin (`HttpOrigin`) with deny-by-default `HostAllowlist`, IPv4/IPv6/IPv4-mapped/NAT64 SSRF blocking, DNS-pinning `SafeDnsResolver`, manual per-hop redirect validation, timeouts, and bounded streaming reads.
- **Caching (`src/cache`):** Sharded filesystem variant cache (`FsCache`) with length-prefixed BLAKE3 canonical keys, crash-safe atomic writes, strong content-based ETags, full cleanup, and cancellation-safe async request coalescing (`Coalescer`).
- **Declarative policy & signing (`src/policy`):** Strictly validated TOML configuration (`murklet.example.toml`, `deny_unknown_fields`, `--check` CLI validation mode) and optional constant-time HMAC-SHA256 request signing on `GET /load`.
- **HTTP server (`src/http`):** Axum transport exposing `GET /healthz`, `GET /load` (with `ETag`, `If-None-Match` `304`, `Cache-Control`, `X-Cache`, optional `Accept`/`Vary` format negotiation, optional diagnostic headers, zero-copy `Bytes` sharing, and semaphore-bounded transform concurrency), and `POST /cache/cleanup`.
- **Tooling & CI:** GitHub Actions workflow (`cargo fmt`, strict `clippy`, `cargo test`), multi-stage `Dockerfile`, ADRs 0001–0002, engineering conventions, and canonical project skills in `.agents/skills/`.
