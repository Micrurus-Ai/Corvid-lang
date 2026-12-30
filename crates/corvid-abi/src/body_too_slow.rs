//! The answer to a request whose body arrived too slowly to be read
//! (docs/proposals/a-server-bounds-how-long-reading-a-request-takes.md):
//! `408`, with this code and sentence in the one shape of a failure.
//!
//! Both servers answer with these, through `corvid_driver::request_limits`,
//! and the OpenAPI description publishes them, so what a client is told to
//! expect is what it gets.

/// The status a body that arrived too slowly is answered with.
pub const STATUS: u16 = 408;
/// The code of that answer.
pub const ERROR: &str = "request_body_timeout";
/// The sentence of that answer, true of a stalled body and of one that
/// trickles.
pub const DETAIL: &str = "the request's body arrived too slowly to be read";
