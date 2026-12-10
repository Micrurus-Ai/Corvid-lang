//! Auth-route wiring for `corvid serve` (slice 52e).
//!
//! Turns an `identity` block into the running login surface,
//! `/auth/{provider}/login|callback|logout|session`. The sign-in
//! decisions a built server makes too live in `corvid_runtime::sign_in`
//! (native callers NC-3a), re-exported here so these paths stay:
//! [`context`] (the configuration built from the `identity` block),
//! [`provider`], [`identity`] and [`pkce`]. What is `corvid serve`'s own:
//!
//! - [`routes`] — the axum handlers of the login surface.
//! - [`renewal`] — renewing a person's kept provider tokens.
//! - [`dev_sign_in`] — the local sign-in page of `corvid serve
//!   --dev-sign-in`.

pub use corvid_runtime::sign_in::context;
pub mod dev_sign_in;
pub use corvid_runtime::sign_in::identity;
pub use corvid_runtime::sign_in::pkce;
pub use corvid_runtime::sign_in::provider;
pub mod renewal;
pub mod routes;

pub use renewal::token_renewer;
