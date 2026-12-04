//! Renewing a kept provider token (user credentials C3b).
//!
//! A provider declared `keep_token: scopes(...), refreshed` keeps the
//! person's refresh token at sign-in. When `by.token(...)` finds the access
//! token expired, the runtime calls the renewer built here, which asks the
//! provider's token endpoint for a new one through the same gateway sign-in
//! uses. A refusal (the person revoked access, or the refresh token
//! expired) makes the runtime delete both tokens; an outage keeps them.

use std::sync::Arc;

use corvid_crypto::Secret;
use corvid_runtime::caller_tokens::{RenewFailure, Renewed, Renewer};

use super::context::AuthContext;
use super::identity::RefreshFailure;

/// The renewer `corvid serve` gives its runtime's kept tokens.
pub fn token_renewer(ctx: &AuthContext) -> Renewer {
    let providers = Arc::new(ctx.providers.clone());
    let gateway = ctx.gateway.clone();
    Arc::new(move |provider: String, refresh: Secret| {
        let providers = providers.clone();
        let gateway = gateway.clone();
        Box::pin(async move {
            let Some(config) = providers.get(&provider).cloned() else {
                return Err(RenewFailure::Unavailable);
            };
            let Some(refresh) = refresh.expose_text().map(str::to_string) else {
                return Err(RenewFailure::Refused);
            };
            // The gateway is a blocking HTTP client.
            let answered = tokio::task::spawn_blocking(move || gateway.refresh(&config, &refresh))
                .await
                .map_err(|_| RenewFailure::Unavailable)?;
            match answered {
                Ok(tokens) => {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|elapsed| elapsed.as_millis() as u64)
                        .unwrap_or(0);
                    Ok(Renewed {
                        token: Secret::from_text(tokens.access_token),
                        expires_ms: tokens.expires_in.map(|secs| now.saturating_add(secs.saturating_mul(1000))),
                        refresh: tokens.refresh_token.filter(|t| !t.trim().is_empty()).map(Secret::from_text),
                    })
                }
                Err(RefreshFailure::Refused(reason)) => {
                    eprintln!("corvid serve: `{provider}` refused a kept refresh token, so the person must sign in again: {reason}");
                    Err(RenewFailure::Refused)
                }
                Err(RefreshFailure::Unavailable(reason)) => {
                    eprintln!("corvid serve: `{provider}` could not renew a kept token now: {reason}");
                    Err(RenewFailure::Unavailable)
                }
            }
        })
    })
}
