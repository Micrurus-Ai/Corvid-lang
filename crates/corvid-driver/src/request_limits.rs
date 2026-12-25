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

/// How much of a body too large to read a Corvid server still takes, and
/// drops, before it answers `413`: a built server (`build/server_render.rs`)
/// and `corvid serve` (`serve_cmd/refused_body.rs`) alike. A server that answers and closes the
/// connection while the body is still arriving cuts the client off: the
/// client's next write fails, and on Windows the close is a reset that can
/// throw the answer away before the client reads it. A body declared
/// larger than this is answered at once.
pub const REFUSED_BODY_DRAIN_BYTES: usize = 4 * REQUEST_BODY_LIMIT_BYTES;

/// The public error code a Corvid server answers a body too large to read
/// with (`413`), and the sentence that goes with it. `corvid serve`
/// answers in these (`serve_cmd/refused_body.rs`); the server `corvid
/// build --target=server` generates writes the same words into its source
/// (`build/server_render.rs`), and
/// `crates/corvid-cli/tests/a_refused_request_is_a_run_on_both_servers.rs`
/// holds the two answers alike.
pub const BODY_TOO_LARGE_ERROR: &str = "body_too_large";
/// The sentence that goes with [`BODY_TOO_LARGE_ERROR`].
pub const BODY_TOO_LARGE_DETAIL: &str = "request exceeds server body limit";

/// How long a Corvid server waits for the rest of a body too large to read
/// before it answers `413` anyway.
pub const REFUSED_BODY_DRAIN_MILLIS: u64 = 2_000;
