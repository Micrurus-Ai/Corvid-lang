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

pub mod pkce;
pub mod provider;
pub mod identity;
pub mod net;
pub mod context;
pub mod answers;
pub mod renewal;
pub mod dev;
