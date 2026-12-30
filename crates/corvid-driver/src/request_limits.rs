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

/// How long a Corvid server waits for a request's whole head (its line and
/// headers) once its first byte arrives, in seconds; and for a new
/// connection's first byte. Past it the connection is closed without an
/// answer (docs/proposals/a-server-bounds-how-long-reading-a-request-takes.md).
pub const HEAD_READ_SECS: u64 = 30;

/// How long a kept-alive connection may wait quietly for its next request,
/// in seconds: longer than the 60 seconds a load balancer keeps an idle
/// connection by default, so one that reuses it never sends as it closes.
pub const KEPT_ALIVE_IDLE_SECS: u64 = 75;

/// The longest wait for more of a request's body, in seconds.
pub const BODY_WAIT_SECS: u64 = 30;

/// After a body's first [`BODY_WAIT_SECS`], the slowest average rate it may
/// arrive at, in bytes a second: the rate Apache's `mod_reqtimeout` uses.
pub const BODY_FLOOR_BYTES_PER_SEC: u64 = 500;

/// The code and sentence a body that arrives too slowly is answered `408`
/// with, on both servers.
pub const BODY_TOO_SLOW_ERROR: &str = "request_body_timeout";
/// The sentence that goes with [`BODY_TOO_SLOW_ERROR`], true of a stalled
/// body and of one that trickles.
pub const BODY_TOO_SLOW_DETAIL: &str = "the request's body arrived too slowly to be read";

/// A test switch that shortens every bound above to this many milliseconds
/// for each of its seconds, so a test does not wait half a minute. Read
/// only by a server built for tests; any other refuses to start with it.
pub const TEST_READ_LIMIT_ENV: &str = "CORVID_TEST_READ_LIMIT_MS";
