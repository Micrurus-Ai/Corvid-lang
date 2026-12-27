//! Signing a person in through the program's `identity` block: the
//! decisions every Corvid server makes the same way (native callers NC-3,
//! `docs/proposals/native-callers.md`). `corvid serve` adapts them to its
//! HTTP routes, and a built server's route runner will serve them too.
//!
//! - [`pkce`] — per-login PKCE / state / nonce material.
//! - [`provider`] — resolve a declared provider to its endpoints, verification method, and client credentials.
//! - [`identity`] — turn a code exchange into a server-verified external identity (verify the ID token, or fetch userinfo).
//! - [`net`] — the production reqwest `ProviderGateway`.
//! - [`context`] — the sign-in configuration built from the `identity`
//!   block, which the sign-in routes read.
//! - [`answers`] — the login, callback, logout and session routes' answers,
//!   without HTTP types.
//! - [`renewal`] — renewing a person's kept provider tokens.

/// The sign-in routes every Corvid server answers for a program with an
/// `identity` block: each one's path, with `{provider}` for the provider's
/// name, what it is called, and the methods it answers. `corvid serve`
/// mounts its router from this list, and a built server matches a path
/// against it through `route_path`, so the two servers answer the same
/// paths. The development sign-in page is served only by a server started
/// with `--dev-sign-in`; on another server it answers 404.
pub const ROUTES: [(&str, &str, &[&str]); 5] = [
    ("/auth/session", "session", &["GET"]),
    ("/auth/logout", "logout", &["POST"]),
    (dev::DEV_SIGN_IN_PATH, "dev", &["GET", "POST"]),
    ("/auth/{provider}/login", "login", &["GET"]),
    ("/auth/{provider}/callback", "callback", &["GET"]),
];

pub mod pkce;
pub mod provider;
pub mod identity;
pub mod net;
pub mod context;
pub mod answers;
pub mod renewal;
pub mod dev;
pub mod plain_http_here;
pub mod public_address;
