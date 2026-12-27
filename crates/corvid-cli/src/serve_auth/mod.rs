//! Auth-route wiring for `corvid serve` (slice 52e).
//!
//! Turns an `identity` block into the running login surface,
//! `/auth/{provider}/login|callback|logout|session`. The sign-in
//! decisions a built server makes too live in `corvid_runtime::sign_in`
//! (native callers NC-3a), with the answers the login routes give;
//! [`context`] (the configuration built from the `identity` block),
//! [`pkce`] and [`renewal`] are re-exported here so their paths stay.
//! What is `corvid serve`'s own:
//!
//! - [`routes`] — the axum handlers adapting the sign-in answers.
//! - [`dev_sign_in`] — the local sign-in page of `corvid serve
//!   --dev-sign-in`.
//! - [`plain_http_here`] — whether the server is reached over plain HTTP on
//!   this computer, where the session cookie is not marked `Secure`.

pub use corvid_runtime::sign_in::context;
pub mod dev_sign_in;
pub use corvid_runtime::sign_in::plain_http_here;
pub use corvid_runtime::sign_in::pkce;
pub use corvid_runtime::sign_in::renewal;
pub mod routes;

pub use renewal::token_renewer;
