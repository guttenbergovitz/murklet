# Murklet

Images under control.

Murklet is an open-source image proxy and on-demand image transformation service, written in Rust.

It fetches images from trusted sources, transforms and optimises them, caches the results, and serves them efficiently over HTTP. Its emphasis is straightforward: dependable image delivery first, backed by explicit policies, predictable caching, and practical observability.

> **Project status:** early release (`0.x`; minor versions may introduce breaking changes). The image proxy core, three origins (local, SSRF-hardened HTTP(S), S3-compatible), per-origin policies, two-tier filesystem cache, and bounded resource isolation are implemented and tested. See the [Changelog](CHANGELOG.md) for the current version and history, [Roadmap](#roadmap-and-milestones) for what is planned, and [Documentation](#documentation) for guides. Path-based URL routes and OpenTelemetry export remain planned.

## Motivation

Murklet exists for two equally candid reasons:

1. **Hands-on engineering in Rust:** It is a deliberate vehicle for working directly with lower-level Rust concepts — ownership and zero-copy boundaries, bounded concurrency, async I/O, FFI trade-offs, and resource isolation — on a real networked service rather than toy exercises.
2. **Real operational friction in existing proxies:** Mature image proxies already exist, yet operating them in practice still exposes recurring pain points: sprawling environment-variable configuration that is hard to audit or test, weak separation of policies per origin, and the need to bolt on an external caching tier even for modest deployments.

Murklet is not trying to differentiate itself merely by being written in Rust, supporting AVIF, or publishing synthetic benchmarks. The aim is a small, dependable image proxy whose behaviour is easy to control, explain, test, and operate:

- **Image proxy first:** Fetching, resizing, cropping, encoding, caching, and HTTP delivery are the core product.
- **Multiple origins:** Image sources are adapters behind a narrow contract, not assumptions baked into the HTTP or processing layers.
- **Secure by default:** Trusted origins, per-origin transformation boundaries, signed requests where appropriate, and bounded use of CPU, memory, network, and storage.
- **Predictable caching:** Canonical transformation specifications, versioned cache identities, and self-contained selective invalidation.
- **Observable decisions:** Offline policy inspection and CI verification (`explain`, `test-policy`), structured logs, and Prometheus metrics without mandating a heavy observability stack.
- **Simple deployment:** A single service that is useful without a database, external caching tier, Kubernetes, or a control plane.

## Capabilities

### Image sources

Murklet is not tied to S3. The origin interface supports different source types without altering the image-processing pipeline, and each origin can enforce its own `[origins.<kind>.policy]` rules.

| Source | Status | Role |
| --- | --- | --- |
| Local filesystem (`[origins.local]`) | Implemented | Serve assets from configured directories with lexical traversal rejection, canonicalised symlink containment, and open-handle file verification. |
| HTTP(S) (`[origins.http]`) | Implemented | Fetch images from explicitly allowlisted remote hosts (`http://`, `https://`) with DNS-pinning SSRF defence and per-hop redirect validation. Disabled by default. |
| S3-compatible storage (`[origins.s3]`) | Implemented | Fetch objects via `s3://` using pure-Rust AWS Signature Version 4 (`SigV4`), supporting AWS S3, Cloudflare R2, MinIO, RustFS, and custom endpoints/prefixes. |
| Additional cloud / custom origins | Planned | Dedicated GCS or Azure Blob adapters behind the origin contract if native provider behaviour warrants them beyond S3 compatibility. |

### Transformations

- **Geometry and layout:** On-demand resize (`w`, `h`), fit modes (`fill`, `contain`, `cover`, `scale-down`), 9-point anchor gravity and normalised focal-point cropping (`fp:x:y`), clockwise rotation (`0`, `90`, `180`, `270`), device pixel ratio (`dpr` `1.0..=3.0`), and resampling kernel selection (`nearest`, `box`, `linear`, `hermite`, `catmullrom`, `bspline`, `gaussian`, `lanczos`).
- **Formats and encoding:** Pure-Rust JPEG, PNG, WebP, GIF, and AVIF output with quality (`q` `1..=100`), alpha background flattening (`bg`), EXIF orientation handling, and configurable animated input handling (`first_frame` or `passthrough`).
- **Format negotiation:** Optional HTTP `Accept` header negotiation (`AVIF > WebP > JPEG > PNG`, intersected with per-origin `allowed_formats`) with automatic `Vary: Accept` and distinct canonical cache keys.
- **Post-resize filter pipeline:** Fixed canonical pipeline supporting `flip` (`h`/`v`/`hv`), `brightness`, `contrast`, `saturation`, `hue`, `gamma`, `grayscale`/`greyscale`, `sepia`, brand monochrome duotone (`tint`/`mono`), `duotone` (`<dark_hex>:<light_hex>`), `invert`/`negative`, `posterize`, `threshold`, `pixelate`, `blur`, `sharpen`, and `vignette`.
- **Policy-controlled watermarks:** Declarative `[watermarks]` mapping logical names to local assets decoded once at startup (zero runtime file I/O or SSRF risk), applied via `wm`, `wm_pos`, `wm_opacity`, and `wm_scale` or per-origin `default_watermark`.

### Cache and delivery

- **Two-tier filesystem cache:** Source-bucketed variant cache (`<shard>/<source_digest>/<variant_key>.<ext>`) plus an optional raw-source cache (`[cache.source]`) so multiple variants of the same remote HTTP(S) or S3 asset share a single upstream fetch.
- **Canonical cache identities:** Versioned, length-prefixed BLAKE3 cache keys where named presets (`?preset=thumb`) and equivalent explicit queries share the same cache entry.
- **Stampede protection:** Cancellation-safe async request coalescing for both variant transformations and remote source fetches.
- **Lifecycle and eviction:** Configurable TTL expiry (`ttl_secs`), disk-budget eviction (`max_total_bytes`) via oldest-`mtime` background sweeps, and crash-safe atomic writes.
- **Selective and full invalidation:** Token-authenticated `POST /cache/purge?url=<source>` (and `POST /cache/cleanup?url=<source>`) for $O(1)$ per-source variant and raw-source eviction, alongside full cache cleanup (`POST /cache/cleanup`), guarded by in-memory invalidation epochs so in-flight writes cannot repopulate stale entries after a purge.
- **HTTP semantics:** Strong content-based `ETag`, `If-None-Match` (`304 Not Modified`), global and per-origin `Cache-Control`, `X-Cache` (`HIT`/`MISS`), and optional `X-Original-*` / `X-Processed-*` diagnostic headers.

### Security and reliability

- **Origin isolation:** Deny-by-default remote origins, strict host allowlists (`exact` and `*.domain`), and optional constant-time HMAC-SHA256 request signing (`server.signing_secret` + `murklet sign`).
- **SSRF and path-traversal defences:** IPv4, IPv6, IPv4-mapped, and NAT64 private/loopback/link-local/metadata range blocking, DNS IP pinning across redirects, and canonicalised filesystem containment.
- **Decompression-bomb and resource guards:** Header-level source dimension and decoded-pixel checks before allocation, bounded streaming reads (`max_input_bytes`), and four-stage backpressure — pending cache-miss admission (`max_pending_transforms`), origin fetch concurrency (`max_concurrent_fetches`), pre-allocation and deadlock-free streaming raw source payload budget (`max_in_flight_source_bytes`, covering raw source bytes only rather than total process RSS, while decoded pixel memory is bounded by `max_concurrent_transforms` × `max_decoded_pixels`), and cancellation-safe CPU transform concurrency (`max_concurrent_transforms`) bound to `spawn_blocking` lifetime — returning `503 Service Unavailable` with `Retry-After` (see [ADR 0004](docs/adr/0004-resource-isolation-and-invalidation-semantics.md), proposed [ADR 0005](docs/adr/0005-embedding-api-for-host-applications.md)).
- **Memory safety:** `#![forbid(unsafe_code)]` across the crate and a pure-Rust default image pipeline (see [ADR 0001](docs/adr/0001-pure-rust-static-image-engine.md)).

### Policies, verification, and observability

- **Declarative TOML configuration:** Strictly validated at startup (`#[serde(deny_unknown_fields)]`) or offline via `murklet --check`.
- **Named presets and per-origin boundaries:** Reusable `[presets.<name>]` definitions and `[origins.<kind>.policy]` controls (`presets_only`, `allowed_presets`, `allowed_formats`, `max_target_dimension`, `default_watermark`, and `cache_control`) so public origins can be locked down without mandatory URL signing (see [ADR 0003](docs/adr/0003-policy-first-differentiation-and-per-origin-boundaries.md)).
- **Offline explainability and CI policy testing:** `murklet explain` inspects how any request resolves against signatures, origin rules, presets, format negotiation, and cache keys; `murklet test-policy` runs declarative TOML test suites (`[[case]]`) in CI to catch policy regressions before deployment.
- **Telemetry:** Structured `tracing` logs (`pretty` or `json` with `RUST_LOG` filtering) and lock-free, low-cardinality Prometheus metrics at `GET /metrics` (`murklet_load_requests_total`, `murklet_transforms_total`, `murklet_in_flight_transforms`, `murklet_in_flight_fetches`, `murklet_in_flight_source_bytes`, `murklet_transform_duration_seconds`, `murklet_cache_cleanups_total`, `murklet_cache_errors_total`, `murklet_backpressure_rejections_total`).

## HTTP API & Transformation Reference

### Endpoints

| Method & Path | Purpose | Authentication / Notes |
| --- | --- | --- |
| `GET /load?<params>` | Fetch, transform, cache, and serve an image variant. | Optional `&sig=<hex>` when `server.signing_secret` is configured. Supports `Accept` negotiation and `If-None-Match`. |
| `GET /healthz` | Liveness / readiness check (`200 OK`, body `ok`). | Public. |
| `GET /metrics` | Prometheus text-format metrics (`version=0.0.4`). | Controlled by `server.metrics_enabled` (`404` when disabled). |
| `POST /cache/purge?url=<source>` | Evict all cached variants (and raw source entry) for a single `<source>` in $O(1)$. | Requires `X-Cache-Cleanup-Token: <token>` matching `server.cleanup_token` (fails closed with `401` if unset). |
| `POST /cache/cleanup` | Evict the entire variant and raw-source cache (or a single source when `?url=<source>` is passed). | Requires `X-Cache-Cleanup-Token: <token>` matching `server.cleanup_token`. |

### `GET /load` query parameters

All transformation parameters below (except `url`, `preset`, and `sig`) can also be declared in `[presets.<name>]` in `murklet.toml`. When a request passes `?preset=<name>`, explicit query parameters override the preset's defaults unless the origin enforces `presets_only = true`.

#### Source, preset & signature

| Parameter | Type / Values | Default | Description |
| --- | --- | --- | --- |
| `url` | `<relative-path>` \| `https://...` \| `s3://...` | *required* | Source asset: relative path (`[origins.local]`), remote URL (`[origins.http]`), or S3 object URI (`[origins.s3]`). |
| `preset` | `<name>` (`[a-zA-Z0-9_-]+`) | — | Apply a named preset declared in `[presets.<name>]`. |
| `sig` | 64-char hex HMAC-SHA256 | — | Request signature over the raw query string (required when `server.signing_secret` is set; generate via `murklet sign`). |

#### Dimensions, fit, geometry & encoding

| Parameter | Values / Range | Default | Description |
| --- | --- | --- | --- |
| `w` | `0..=max_target_dimension` (`0` = unset) | original | Target width in pixels (scaled proportionally when `h` is omitted). |
| `h` | `0..=max_target_dimension` (`0` = unset) | original | Target height in pixels (scaled proportionally when `w` is omitted). |
| `dpr` | `1.0..=3.0` | `1.0` | Device pixel ratio multiplier applied to `w` and `h` (still bounded by `max_target_dimension`). |
| `fit` | `fill`, `contain`, `cover`, `scale-down` | `fill` | `fill` stretches when both `w` & `h` are set; `contain` fits inside `w×h`; `cover` fills `w×h` and crops overflow using `gravity`; `scale-down` behaves like `contain` without upscaling. |
| `gravity` | `center` (`ce`), `north` (`no`/`top`), `south` (`so`/`bottom`), `east` (`ea`/`right`), `west` (`we`/`left`), `nw` (`north-west`), `ne` (`north-east`), `sw` (`south-west`), `se` (`south-east`), or `fp:<x>:<y>` (`0.0..=1.0`) | `center` | Crop anchor or normalised focal point used when `fit=cover` (for example `gravity=fp:0.35:0.2`). |
| `rotate` | `0`, `90`, `180`, `270` | `0` | Clockwise rotation in degrees applied after EXIF orientation normalisation. |
| `filter` | `nearest`, `box`, `linear`, `hermite`, `catmullrom`, `bspline`, `gaussian`, `lanczos` | auto (`lanczos` downscale, `catmullrom` upscale) | Resampling kernel used by SIMD `fast_image_resize`. |
| `f` | `jpg` / `jpeg`, `png`, `gif`, `webp`, `avif` | `jpeg` (or `Accept` negotiated) | Output encoding format. When omitted and `server.accept_negotiation = true`, negotiated from `Accept`. |
| `q` | `1..=100` | `75` | Lossy encoding quality for `jpeg`, `webp`, and `avif` (ignored in cache keys for lossless `png`/`gif`). |
| `bg` | 3- or 6-digit RGB hex (e.g. `fff`, `f5f5f5`, `#1a1a1a`) | — | Flattens alpha transparency onto a solid background colour before encoding. |

#### Post-resize colour, tonal & creative filters

Filters execute in a fixed canonical order after resizing so parameter ordering in the URL never fragments the cache:

| Parameter (Aliases) | Values / Range | Default | Description |
| --- | --- | --- | --- |
| `flip` | `h`, `v`, `hv` (`vh`, `both`) | none | Horizontal, vertical, or dual-axis mirror flip. |
| `brightness` | `-100..=100` | `0` | Additive luminance shift. |
| `contrast` | `-100..=100` | `0` | Midpoint contrast adjustment. |
| `saturation` | `-100..=100` | `0` | Colour saturation adjustment (`-100` removes chroma). |
| `hue` | `-360..=360` | `0` | Hue rotation in degrees. |
| `gamma` | `0.2..=5.0` | `1.0` | Tonal gamma correction via 256-entry LUT. |
| `grayscale` (`greyscale`) | `true`, `false`, `1`, `0` | `false` | Converts the image to greyscale luma. |
| `sepia` | `0..=100` (or `true`=`100`, `false`=`0`) | `0` | Sepia tone blend intensity. |
| `tint` (`mono`, `monochrome`) | 3- or 6-digit RGB hex (e.g. `1a73e8`) | — | Brand monochrome ramp mapping `black -> tint -> white` while preserving alpha. |
| `duotone` | `<dark_hex>:<light_hex>` (e.g. `0f172a:38bdf8`) | — | Maps pixel luminance across a two-colour shadow-to-highlight gradient. |
| `invert` (`negative`) | `true`, `false`, `1`, `0` | `false` | Inverts RGB channels (`255 - c`) while preserving alpha. |
| `posterize` | `2..=16` | — | Quantises each colour channel into $N$ discrete tonal levels. |
| `threshold` | `0..=255` | — | High-contrast binary 1-bit black/white luminance threshold. |
| `pixelate` | `2..=64` | — | Downsamples pixel blocks of size $N \times N$ pixels. |
| `blur` | `0.5..=20.0` | — | Gaussian blur sigma. |
| `sharpen` | `0.5..=10.0` | — | Unsharp-mask sharpening sigma. |
| `vignette` | `0..=100` | `0` | Radial edge darkening strength. |

#### Policy-controlled watermarks

Watermarks reference logical names declared in `[watermarks]` in `murklet.toml` (for example `brand = "./assets/logo.png"`). Arbitrary file paths or remote watermark URLs are never accepted in query strings.

| Parameter (Aliases) | Values / Range | Default | Description |
| --- | --- | --- | --- |
| `wm` (`watermark`) | `<name>` declared in `[watermarks]` | per-origin `default_watermark` or none | Logical watermark identifier to composite over the image. |
| `wm_pos` | Any `gravity` anchor (`se`, `center`, `nw`, `fp:0.5:0.5`, etc.) | `se` (`south-east`) | Watermark placement (non-centred edge anchors include a 2% margin). |
| `wm_opacity` | `1..=100` | `50` | Watermark alpha opacity percentage (`100` = fully opaque). |
| `wm_scale` | `5..=100` | `20` | Target watermark width as a percentage of the output image's width. |

### Transformation examples

```bash
# 1. Resize a local image to 800px wide WebP at quality 82 (height scaled proportionally)
curl -sS "http://127.0.0.1:9876/load?url=products/shoe.jpg&w=800&q=82&f=webp" -o shoe.webp

# 2. Smart focal-point cover crop (400x400 @ 2x DPR -> 800x800 AVIF) centred on a face at (35%, 20%)
curl -sS "http://127.0.0.1:9876/load?url=portraits/ada.jpg&w=400&h=400&dpr=2&fit=cover&gravity=fp:0.35:0.2&f=avif" -o ada.avif

# 3. Fetch from an S3 origin, apply a duotone palette, subtle vignette, and brand watermark
curl -sS "http://127.0.0.1:9876/load?url=s3://media/hero.png&w=1200&duotone=0f172a:38bdf8&vignette=35&wm=brand&wm_pos=se&wm_opacity=60&wm_scale=15&f=webp" -o hero.webp

# 4. Use a named preset with an explicit width override (shares cache key with equivalent explicit query)
curl -sS "http://127.0.0.1:9876/load?url=products/shoe.jpg&preset=thumb&w=400" -o thumb.webp

# 5. Flatten a transparent PNG onto a light grey background and encode as JPEG
curl -sS "http://127.0.0.1:9876/load?url=logos/mark.png&w=600&bg=f4f4f5&f=jpeg&q=90" -o mark.jpg
```

## Architecture

```text
Client / CDN
     |
HTTP request (GET /load)
     |
Signature check + origin routing + per-origin policy
     |
Preset expansion + Accept negotiation + canonical variant key
     |
Variant cache lookup ------ hit ------> HTTP response (200 / 304)
     |
    miss (coalesced per variant key; pending admission guard)
     |
Raw-source cache / coalesced origin fetch (fetch concurrency + streaming byte budget)
     |
Transform permit -> spawn_blocking (header guard -> decode -> crop/resize -> filters -> watermark -> encode)
     |
Invalidation-epoch-guarded atomic cache write
     |
HTTP response
```

The diagram illustrates conceptual responsibilities rather than mandatory network hops. Conditional requests and cache hits bypass origin fetching and image processing altogether.

Design principles: clear boundaries between transport, origins, security policy, image processing, and caching (see [ADR 0002](docs/adr/0002-single-crate-module-boundaries.md)); explicit domain types and failure modes; bounded concurrency; minimal dependencies; and a replaceable processing engine without speculative abstraction.

## Technology stack

- **Runtime:** Rust (edition 2024), Tokio, and Axum/Hyper.
- **Configuration & CLI:** Serde and TOML (`murklet.example.toml`, strict `deny_unknown_fields`, `--check`, `explain`, `test-policy`, and `sign`).
- **Image engine:** Pure-Rust stack (`image` + SIMD `fast_image_resize` + `ravif`/`rav1e`) behind a replaceable engine boundary (see [ADR 0001](docs/adr/0001-pure-rust-static-image-engine.md)).
- **Telemetry:** `tracing` (`pretty` / `json` logs), lock-free Prometheus `/metrics`, and planned optional OpenTelemetry integration.
- **Testing:** Unit, integration, and deterministic boundary-fuzz tests (`tests/boundary_fuzz.rs`), pressure/concurrency stress tests (`task stress`), declarative policy test suites (`murklet test-policy`), Criterion benchmarks (`task bench`), and HTTP smoke tests (`task smoke`).

Rust is an implementation choice, not a substitute for architectural discipline or scrutiny of dependencies.

## Roadmap and milestones

| Milestone | Status | Focus |
| --- | --- | --- |
| **0.1 — Image proxy core** | Released | Local and SSRF-hardened HTTP(S) origins, core resize/quality/format pipeline (JPEG/PNG/WebP/GIF), HMAC signing, sharded filesystem cache with request coalescing, and HTTP caching (`ETag`, `304`, `Cache-Control`). |
| **0.2 — AVIF & developer workflow** | Released | Pure-Rust AVIF encoding, `Accept` header negotiation (`AVIF > WebP > JPEG > PNG`), and Taskfile workflow automation. |
| **0.3 — Presets, observability & SIMD** | Released | Structured `pretty`/`json` logs, Prometheus `/metrics`, declarative `[presets.*]`, `murklet explain` CLI, SIMD `fast_image_resize`, and Criterion benchmarks. |
| **0.4 — S3, geometry, filters & eviction** | Released | Pure-Rust S3-compatible (`SigV4`) origin, fit/crop/gravity/focal-point/rotation/DPR/alpha flattening, post-resize colour & monochrome filters, and cache TTL + disk-budget eviction sweeps. |
| **0.5 — Creative filters, watermarks & hardening** | Released | Creative filters (`duotone`, `posterize`, `threshold`, `pixelate`, `vignette`), startup-loaded `[watermarks]`, raw-source cache (`[cache.source]`), transform queue backpressure (`503 Retry-After`), and `murklet sign`. |
| **0.6 — Policy-first control & cache invalidation** | Released | Per-origin policies (`[origins.<kind>.policy]` with `presets_only`), source-bucketed $O(1)$ selective cache purge (`POST /cache/purge`), and declarative CI policy test runner (`murklet test-policy`) per [ADR 0003](docs/adr/0003-policy-first-differentiation-and-per-origin-boundaries.md). |
| **0.7 — Resource isolation, invalidation epochs & architecture** | Released | Cache error metrics (`murklet_cache_errors_total`), bounded fetch/pending/memory limits (`max_concurrent_fetches`, `max_pending_transforms`, `max_in_flight_source_bytes`), linearisable `InvalidationTracker` epochs against purge-vs-write races, `application::load` orchestration split, and `cache_evict` Criterion benchmarks. |
| **0.8 — Pressure observability, stress & fuzz hardening** | Released | Backpressure rejection counters (`murklet_backpressure_rejections_total`), live in-flight fetch/byte gauges, reproducible pressure stress tests (`task stress`), deterministic boundary-fuzz tests (`tests/boundary_fuzz.rs`), SSRF backslash/control-char hardening, cancellation-safe `spawn_blocking` permits, accurate CPU transform duration histogram, and [ADR 0004](docs/adr/0004-resource-isolation-and-invalidation-semantics.md). |
| **0.9 — Pre-allocation streaming memory budgets** | Released | `ByteBudget` / `ByteReservation` enforced before buffer pre-allocation and incrementally per streamed HTTP/S3/local chunk, chunked slow-HTTP abort verification, mixed cancellation/overload stress suite, and explicit purge contract. |
| **0.10+ — Interoperability & telemetry** | Planned | A documented embedding API and Cargo features for library hosts (proposed in [ADR 0005](docs/adr/0005-embedding-api-for-host-applications.md)), optional path-based URL routes, OpenTelemetry trace export, migration ergonomics for established proxy URL formats, and comparative benchmarks. |

## Non-goals

Murklet is not a digital asset manager, browser image editor, image generation service, generic API gateway, mandatory distributed platform, or governance dashboard disguised as an image proxy.

## Embedding in a Rust application

Murklet can run inside another Rust service instead of as a separate proxy
([ADR 0005](docs/adr/0005-embedding-api-for-host-applications.md)). Pick the
features you need:

| Feature | Default | Adds |
| --- | --- | --- |
| `cli` | yes | The `murklet` binary and its log subscriber |
| `http-origin` | yes | The allowlisted HTTP(S) origin (`reqwest`) |
| `s3` | yes | The S3-compatible origin (`reqwest`) |
| `avif` | yes | AVIF encoding (`rav1e`, slow to compile and encode) |

The binary and container enable all of them. A host that reads local files
needs none:

```toml
murklet = { git = "https://github.com/guttenbergovitz/murklet", tag = "v0.10.0", default-features = false }
```

Without a feature, enabling its origin in the configuration fails at
startup, requesting `f=avif` returns `415` and `Accept` negotiation skips
AVIF. Metrics have no extra dependencies and are always compiled.

Build the service from configuration text and serve variants from your own
routes:

```rust
use axum::http::HeaderMap;
use murklet::{Murklet, policy::MurkletConfig};

let config = MurkletConfig::from_toml_str(&std::fs::read_to_string("murklet.toml")?)?;
let murklet = Murklet::from_config(&config)?;
let _sweeper = murklet.spawn_eviction_sweep();

// In a request handler: the response is the one `GET /load` returns.
let response = murklet
    .load("url=media/harbour.png&preset=card&gravity=fp:0.3:0.6", &request_headers)
    .await;

// After replacing or deleting an original:
murklet.purge("media/harbour.png").await?;
```

`Murklet`, `BuildError` and `CacheOperationError` are the stable host
surface; the other public modules may change in minor releases. Hosts that
add a per-image focal point to presets should keep Murklet behind their own
routes and leave `presets_only` off, because it also forbids `gravity`.

## Quickstart

Requires Rust 1.88+ (edition 2024; the code uses `let` chains). If you have [Task](https://taskfile.dev/) installed, common development workflows are available in [Taskfile.yml](Taskfile.yml):

```bash
# Run the full CI gate (format, Clippy, tests)
task check

# Start Murklet locally with optimised release build (recommended for AVIF)
task dev:release

# In another terminal, run the HTTP smoke test (healthz, MISS, HIT, 304)
task smoke

# Inspect how Murklet evaluates a request, origin policy, and canonical cache key
cargo run -- explain "/load?url=sample.png&w=400&f=webp" murklet.example.toml

# Run a declarative TOML policy test suite offline (CI verification)
cargo run -- test-policy policy-tests.example.toml murklet.example.toml

# Generate a signed /load URL when server.signing_secret is configured
cargo run -- sign "/load?url=sample.png&w=400&f=webp" murklet.toml

# Run reproducible image-engine and cache-eviction benchmarks
task bench

# Measure RSS, CPU, and latency of a live release build (see docs/benchmarks.md)
task bench:live

# Run pressure and concurrency stress tests (stampede, backpressure, cancellation, purge)
task stress
```

Or run Cargo directly:

```bash
# 1. Prepare a configuration file and sample assets directory
cp murklet.example.toml murklet.toml
mkdir -p assets

# 2. Validate configuration without starting the server
cargo run -- --check murklet.toml

# 3. Start Murklet (binds 127.0.0.1:9876 by default)
cargo run -- murklet.toml
```

Operational endpoints:

```bash
# Health check and Prometheus metrics
curl http://127.0.0.1:9876/healthz
curl http://127.0.0.1:9876/metrics

# Selectively purge all cached variants (and raw source cache) for a single source image
curl -X POST -H "X-Cache-Cleanup-Token: <token>" \
  "http://127.0.0.1:9876/cache/purge?url=sample.png"

# Purge the entire cache (when server.cleanup_token is configured)
curl -X POST -H "X-Cache-Cleanup-Token: <token>" http://127.0.0.1:9876/cache/cleanup
```

To run the published multi-arch container image (`linux/amd64`, `linux/arm64`) from Docker Hub, or build locally:

```bash
docker run --rm -p 9876:9876 \
  -v "$PWD/assets:/app/assets:ro" \
  -v murklet-cache:/app/cache \
  guttenbergovitz/murklet:latest

# Or build locally
task docker:build   # or: docker build -t murklet:local .
```

## Documentation

- [Documentation index](docs/README.md) — where to find what.
- [Operations guide](docs/operations.md) — container usage, `503` reasons and tuning, memory sizing, cache and purge behaviour, metrics reference.
- [Empirical Benchmarks & Resource Sizing](docs/benchmarks.md) — measured RSS, CPU, p50/p95/p99 latency, backpressure behaviour, and cache eviction timings.
- [Architecture Decision Records](docs/adr/README.md) — why key decisions were made ([ADR 0001](docs/adr/0001-pure-rust-static-image-engine.md), [ADR 0002](docs/adr/0002-single-crate-module-boundaries.md), [ADR 0003](docs/adr/0003-policy-first-differentiation-and-per-origin-boundaries.md), [ADR 0004](docs/adr/0004-resource-isolation-and-invalidation-semantics.md)).
- [Engineering and Git Conventions](docs/conventions.md) — coding standards, Git Flow, SemVer, commit guidelines, and the local quality gate.
- [Example Configuration](murklet.example.toml) and [Example Policy Test Suite](policy-tests.example.toml) — annotated starting points.
- [Changelog](CHANGELOG.md) — release history.

## Licence

Dual-licensed under either of:

- [MIT Licence](LICENSE-MIT)
- [Apache Licence, Version 2.0](LICENSE-APACHE)

at your option. Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Murklet shall be dual-licensed as above, without any additional terms or conditions.
