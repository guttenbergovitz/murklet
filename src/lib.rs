//! Murklet — an image proxy and on-demand image transformation service.
//!
//! The crate is organised into explicit architectural boundaries so each concern
//! can be tested, reasoned about, and replaced independently:
//!
//! - [`domain`] — core value types, canonical transformation specs, and domain errors.
//! - [`policy`] — declarative allowlists, transformation rules, and resource limits.
//! - [`origin`] — source adapters (HTTP(S), local filesystem, S3-compatible storage).
//! - [`engine`] — image decoding, transformation, and encoding behind a narrow boundary.
//! - [`cache`] — variant storage, canonical key indexing, invalidation epochs, and request coalescing.
//! - [`application`] — load, fetch, transform, cache, and invalidation orchestration.
//! - [`http`] — transport layer: request parsing, response headers, and status mapping.
//! - [`service`] — the embedding facade for host applications (ADR 0005).
//!
//! Hosts should depend on [`Murklet`] and the types it names; they follow
//! semantic versioning. The other modules are public for tests and inspection and may
//! change in minor releases.

pub mod application;
pub mod cache;
pub mod domain;
pub mod engine;
pub mod http;
pub mod origin;
pub mod policy;
pub mod service;

pub use service::{BuildError, CacheOperationError, Murklet};
