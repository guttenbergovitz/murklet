# 0005. Embedding API for host applications

## Status

Accepted

## Context

Murklet is a single crate with a library and a thin binary (ADR 0002), so
other Rust services can already depend on it. Seder, a self-hosted CMS,
wants image derivatives in its own process rather than as a second service:
it keeps media records with a storage key and focal point, serves stable
`/media/{id}/{preset}.{ext}` URLs, and would ask Murklet for
`url=<key>&preset=<name>&gravity=fp:<x>:<y>`. Other hosts, such as a static
site generator, a gallery or an application backend that stores user
uploads, have the same need: delivery without running and configuring a
separate proxy.

Embedding today has three problems:

- `AppState` is assembled in `src/main.rs` from the configuration, origins,
  caches, watermarks and limits. A host must copy that wiring and keep it in
  step with every release.
- Every module is public, so internal refactoring can break hosts. There is
  no documented contract to keep stable.
- Every dependency is unconditional: the CLI and log subscriber, `reqwest`
  for the HTTP origin, the S3 signer, metrics and the AVIF encoder, which is
  slow to compile. A host that reads local files and serves WebP pays for
  all of them.

The options are to keep the binary as the only supported interface, to
document the current modules as the embedding API, or to add a small facade
and feature flags.

## Decision

Add a small, documented embedding facade and make optional subsystems Cargo
features.

- A constructor that builds the complete service from `MurkletConfig`,
  replacing the wiring in `main.rs`, which then uses it too.
- Operations a host needs without HTTP routing: load a variant from a raw
  `/load` query string and the request headers, returning the same HTTP
  response as the route (image with `ETag`, `Cache-Control` and `Vary`,
  `304`, or an error status such as `400`, `404`, `413` or `503` with
  `Retry-After`) so a host can return it unchanged; purge one source; clean
  the cache; list the configured preset names; and start the eviction
  sweep.
- `router()` remains for hosts that nest Murklet's routes directly.
- `presets_only` also forbids explicit `gravity`, so a host that adds a
  per-image focal point to a preset should not expose Murklet directly and
  leaves `presets_only` off.
- Features for the CLI and log subscriber, the HTTP origin, the S3 origin,
  metrics and AVIF. The binary and the published image enable all of them;
  a library host enables what it uses.
- The facade and its types follow SemVer from the release that adds them.
  Other modules stay public for now but are documented as internal and may
  change in minor releases.
- Releases stay tagged so hosts can pin a git dependency.

## Consequences

- Hosts get one constructor and a short list of operations; the binary uses
  the same path, so the facade is exercised by every deployment.
- Feature combinations need CI coverage, at least the default, the full set
  and a minimal local-only build.
- Code behind disabled features must not leak into the facade's signatures.
- An embedded Murklet shares the host's process. Its pre-allocation limits
  still bound memory and CPU, but a host that needs full fault isolation
  should run the service instead.
- Publishing to crates.io remains a separate decision.
