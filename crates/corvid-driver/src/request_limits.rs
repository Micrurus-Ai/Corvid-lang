//! How large a request body a Corvid server reads.
//!
//! `corvid serve` reads a route's body through axum's `Bytes` extractor,
//! whose default limit is 2 MiB, and the server `corvid build
//! --target=server` generates reads the same amount
//! (`build/server_render.rs`), so a body one server takes the other takes
//! too. `crates/corvid-cli/tests/native_routes.rs` sends both a body one
//! byte over the limit.

/// The largest request body a Corvid server reads, in bytes.
pub const REQUEST_BODY_LIMIT_BYTES: usize = 2 * 1024 * 1024;
