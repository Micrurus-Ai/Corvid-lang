//! Auth-route wiring for `corvid serve` (slice 52e).
//!
//! Turns an `identity` block into the running login surface —
//! `/auth/{provider}/login|callback|logout|session` — wired to the
//! `corvid-runtime` auth storage and JWT/userinfo identity
//! verification. The submodules split by responsibility:
//!
//! - [`provider`] — resolve a declared provider to its endpoints,
//!   verification method, and client credentials.
//! - [`identity`] — turn a code exchange into a server-verified external
//!   identity (verify the ID token, or fetch userinfo).
//! - [`pkce`] — per-login PKCE / state / nonce material, held in
//!   `corvid_runtime::sign_in` with the other sign-in decisions.
//! - [`net`] — the production reqwest `ProviderGateway`.
//! - [`context`] — the serve-time auth configuration built from the
//!   `identity` block.
//! - [`dev_sign_in`] — the local sign-in page of `corvid serve
//!   --dev-sign-in`.

pub mod context;
pub mod dev_sign_in;
pub use corvid_runtime::sign_in::identity;
pub use corvid_runtime::sign_in::net;
pub use corvid_runtime::sign_in::pkce;
pub use corvid_runtime::sign_in::provider;
pub mod renewal;
pub mod routes;

pub use renewal::token_renewer;
