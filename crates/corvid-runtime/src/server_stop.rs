//! How a server stops when its operator stops it: it finishes the requests
//! in flight, and gives them this long before it stops anyway. Both
//! servers keep this one deadline: `corvid serve`, and a server built with
//! `corvid build --target=server`, whose generated source reads it when it
//! is built.

/// The seconds a stopped server gives its requests in flight.
pub const DRAIN_SECONDS: u64 = 30;

/// What a server says when it starts finishing its requests in flight.
pub const DRAINING: &str = "draining active requests";

/// What a server says when its deadline passes with requests still in
/// flight, which it then stops without finishing.
pub fn deadline_passed() -> String {
    format!("{DRAIN_SECONDS}-second drain deadline expired")
}
