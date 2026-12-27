//! Whether a server is reached over plain HTTP on this computer only,
//! where a session cookie marked `Secure` cannot do its work.
//!
//! `Secure` tells a browser to return a cookie only over HTTPS. Chrome and
//! Firefox make an exception for a loopback address; Safari does not, so a
//! developer trying an application at `http://127.0.0.1:8080` in Safari
//! signed in and was sent back to sign in for ever, with a development
//! sign-in and with a real provider alike (found on macOS, 2026-12-15;
//! proposal "Local development sign-in", amendment of that date).
//!
//! So where the server's own address is plain HTTP on this computer, the
//! cookie is not marked, and `corvid serve` says so when it starts. The
//! decision is taken once, from the address the server was told to listen
//! on and the public address it was given. It is never taken from a
//! request: behind a proxy a request can claim any host. A server that
//! listens on another address, or was given an `https` public address,
//! keeps the mark, and that is every deployment: an application with
//! sign-in needs its public address set for a provider to send a person
//! back to it.

use std::net::SocketAddr;

use super::dev::is_this_computer;

/// What a server prints when it leaves the mark off, after its own name.
pub const NOTE: &str = "this server is reached over plain HTTP on this computer, so its session cookie is not marked `Secure` (Safari returns a `Secure` cookie only over HTTPS). Behind HTTPS, set CORVID_PUBLIC_URL to the https address and the cookie is marked.";

/// Where a built server tells its runners the address it was told to
/// listen on, set by the server for every runner it starts, so a runner
/// decides the cookie by the same rule from the same address.
pub const SERVER_LISTEN_ENV: &str = "CORVID_SERVER_LISTEN";

/// Leave `ctx`'s session cookie unmarked when the server, told to listen on
/// `listen` and given `public_url`, is reached over plain HTTP on this
/// computer, and say whether it did. Both servers decide here, once, from
/// what they were told; never from a request.
pub fn leave_the_cookie_unmarked_here(ctx: &mut super::context::AuthContext, listen: &str, public_url: Option<&str>) -> bool {
    if ctx.cookie.secure && reached_over_plain_http_on_this_computer(listen, public_url) {
        ctx.cookie.secure = false;
        return true;
    }
    false
}

/// Whether a server told to listen on `listen`, and given `public_url` as
/// the address people reach it at (if any), is reached over plain HTTP on
/// this computer only.
pub fn reached_over_plain_http_on_this_computer(listen: &str, public_url: Option<&str>) -> bool {
    let listens_here = match listen.parse::<SocketAddr>() {
        Ok(address) => address.ip().is_loopback(),
        Err(_) => is_this_computer(listen),
    };
    if !listens_here {
        return false;
    }
    match public_url.map(str::trim).filter(|url| !url.is_empty()) {
        None => true,
        Some(url) => url.strip_prefix("http://").is_some_and(is_this_computer),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The case that failed in Safari: the address `corvid new board`
    /// prints, with nothing else said.
    #[test]
    fn a_server_on_this_computer_with_no_public_address_is_plain_http_here() {
        for listen in ["127.0.0.1:8080", "[::1]:8080", "localhost:8080", "127.0.0.1:0"] {
            assert!(reached_over_plain_http_on_this_computer(listen, None), "{listen}");
            assert!(reached_over_plain_http_on_this_computer(listen, Some("  ")), "{listen}, a blank public address");
        }
        assert!(reached_over_plain_http_on_this_computer("127.0.0.1:8080", Some("http://127.0.0.1:8080")));
        assert!(reached_over_plain_http_on_this_computer("127.0.0.1:8080", Some("http://localhost:8080/")));
    }

    /// Every way a deployment is reached keeps the mark: another address,
    /// an `https` public address (a proxy in front, on this computer or
    /// not), a public address that names another host.
    #[test]
    fn a_server_reached_any_other_way_keeps_the_mark() {
        assert!(!reached_over_plain_http_on_this_computer("0.0.0.0:8080", None));
        assert!(!reached_over_plain_http_on_this_computer("192.168.1.20:8080", None));
        assert!(!reached_over_plain_http_on_this_computer("127.0.0.1:8080", Some("https://app.example.com")));
        assert!(!reached_over_plain_http_on_this_computer("127.0.0.1:8080", Some("https://localhost:8443")));
        assert!(!reached_over_plain_http_on_this_computer("127.0.0.1:8080", Some("http://app.example.com")));
        assert!(!reached_over_plain_http_on_this_computer("127.0.0.1:8080", Some("http://127.0.0.1.example.com")));
        assert!(!reached_over_plain_http_on_this_computer("127.0.0.1:8080", Some("app.example.com")));
    }
}
