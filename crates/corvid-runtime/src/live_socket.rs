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
