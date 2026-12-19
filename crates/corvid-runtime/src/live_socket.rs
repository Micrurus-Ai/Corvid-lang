//! The live socket's fixed terms, which `corvid serve` and a server that
//! `corvid build --target=server` makes both follow
//! (`docs/proposals/real-time.md`, `docs/proposals/live-routes-in-a-built-server.md`):
//! where it is served, the subprotocols it speaks, how long it waits, how
//! far a subscriber may fall behind, and the codes it closes with. The
//! generated server inlines each value, so the two cannot drift.

/// Where a page opens the socket.
pub const PATH: &str = "/.well-known/corvid/live";

/// Subscriptions only.
pub const PROTOCOL: &str = "corvid.live.v1";

/// Subscriptions and action calls.
pub const ACTION_PROTOCOL: &str = "corvid.live.v2";

/// Seconds of quiet before the server pings, and again before it closes a
/// connection that did not answer.
pub const IDLE_SECONDS: u64 = 30;

/// How many frames a subscriber may have waiting before it is sent a fresh
/// snapshot in their place.
pub const BACKLOG: usize = 64;

/// The server is shutting down.
pub const CLOSE_SHUTDOWN: u16 = 1000;

/// The page sent something the protocol does not allow, or did not answer
/// a ping.
pub const CLOSE_PROTOCOL: u16 = 1002;

/// The session ended (signed out, revoked, rotated or expired), or its
/// authority changed while replies it may no longer see were in flight.
pub const CLOSE_SESSION_ENDED: u16 = 1008;

/// The server could not go on serving the connection.
pub const CLOSE_UNAVAILABLE: u16 = 1011;

/// Whether a socket's opening comes from this server's own pages: its
/// single `Origin` is the server's own origin (`browser_answers::own_origin`,
/// from the public base URL or the `Host`), over HTTP or HTTPS.
pub fn same_origin(origin: Option<&str>, host: Option<&str>, public_base: Option<&str>) -> bool {
    let Some(origin) = origin else {
        return false;
    };
    crate::browser_answers::own_origin(host, public_base)
        .is_some_and(|url| matches!(url.scheme(), "https" | "http") && origin == url.origin().ascii_serialization())
}

/// The answer to an action call on the socket that the server refuses
/// before any action runs: an `action_result` frame whose body is the
/// refusal's public JSON.
pub fn action_refusal(call: u64, status: u16, code: &str, detail: &str) -> String {
    let body = serde_json::json!({ "error": code, "detail": detail }).to_string();
    serde_json::json!({ "type": "action_result", "call": call, "status": status, "body": body, "run": null }).to_string()
}

/// A call to an action the program does not have.
pub const UNKNOWN_ACTION: (u16, &str, &str) = (404, "unknown_action", "No such action.");

/// A call while the page already waits on as many as it may.
pub const TOO_MANY_CALLS: (u16, &str, &str) = (429, "too_many_calls", "Wait for an outstanding action to finish.");

/// How many action calls one page may wait on at once.
pub const MOST_CALLS_IN_FLIGHT: usize = 32;

/// The largest message a page may send on a socket that offers action
/// calls, checked before it is read as JSON.
pub const MOST_MESSAGE_BYTES: usize = 4 * 1024 * 1024;

/// The most bytes an action call's input may hold.
pub const MOST_INPUT_BYTES: usize = 2 * 1024 * 1024;

/// A call to an action that answers a stream, which the socket does not carry.
pub const STREAMING_ACTION: (u16, &str, &str) = (400, "streaming_action", "Read this action through its streaming endpoint.");

/// A call whose input is larger than [`MOST_INPUT_BYTES`].
pub const INPUT_TOO_LARGE: (u16, &str, &str) = (413, "input_too_large", "The action input is too large.");

/// A call whose CSRF token cannot be sent as a header.
pub const CSRF_INVALID: (u16, &str, &str) = (403, "csrf_invalid", "Invalid CSRF token.");
