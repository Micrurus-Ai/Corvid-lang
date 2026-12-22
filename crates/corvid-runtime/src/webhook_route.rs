//! A `verified` route's check, shared by both servers (verified webhooks).
//!
//! A route declared `verified <scheme>(secret: "<NAME>", within: ...)` is
//! a provider's signed call. Its secret is read once at startup, and a
//! missing or unusable one refuses to start, as a connector credential
//! does. Each delivery's signature is checked over the exact bytes that
//! arrived, by `corvid-connector-runtime`'s verifier, before the body is
//! decoded, any policy runs or the handler sees anything.
//!
//! `corvid serve` calls this from its request path and answers a refusal
//! 401; a built server's route runner calls it on the body it reads from
//! standard input and exits with `UNAUTHENTICATED_EXIT`, which its server
//! answers 401 with the same body.
//!
//! The trace records each delivery as `webhook.verified` or
//! `webhook.refused`, with the route, the scheme and the provider's
//! delivery id where its headers carry one. Neither the secret nor the
//! signature is ever recorded, and no refusal says either.

use corvid_connector_runtime::{
    verify_webhook, ReplayWindow, WebhookProvider, WebhookVerificationOutcome, WebhookVerifyInputs,
};
use corvid_crypto::Secret;
use std::collections::BTreeMap;

use crate::Runtime;

/// A verified route's scheme, secret and window, resolved at startup.
pub struct RouteWebhook {
    provider: WebhookProvider,
    secret: Secret,
    window: ReplayWindow,
}

/// Why a delivery was refused: the public error code and its sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebhookRefusal {
    pub error: &'static str,
    pub detail: String,
}

impl RouteWebhook {
    /// The route's verification, or `None` for an ordinary route. Fails
    /// with the sentence to stop on when the secret is not set or cannot
    /// key the scheme, so the server refuses to start instead of refusing
    /// every delivery.
    pub fn load(route: &corvid_ir::IrRoute, runtime: &Runtime) -> Result<Option<Self>, String> {
        let Some(clause) = &route.verified else { return Ok(None) };
        let place = format!("route `{} {}`", route.method.as_str(), route.path);
        Self::from_clause(&place, clause, runtime).map(Some)
    }

    /// The verification `clause` declares, for the route `place` names.
    pub fn from_clause(place: &str, clause: &corvid_ir::IrWebhookVerification, runtime: &Runtime) -> Result<Self, String> {
        // The checker accepts only the schemes the verifier implements;
        // `the_checker_and_the_verifier_know_the_same_schemes` holds the
        // two lists equal.
        let provider = WebhookProvider::from_slug(&clause.scheme)
            .ok_or_else(|| format!("{place} names `{}`, a scheme this server cannot verify", clause.scheme))?;
        let read = runtime.read_env_secret(&clause.secret).map_err(|error| error.to_string())?;
        let Some(text) = read.value else {
            return Err(format!(
                "{place} is verified with `{}`, but the secret `{}` is not set; set it to the signing secret the provider gave you",
                clause.scheme, clause.secret
            ));
        };
        let secret = Secret::from_text(text);
        provider
            .signing_key(&secret)
            .map_err(|problem| format!("{place}: the secret `{}` cannot sign `{}` deliveries: {problem}", clause.secret, clause.scheme))?;
        let window = match clause.window_secs {
            Some(seconds) => ReplayWindow::Within { max_age_ms: seconds.saturating_mul(1_000) },
            None => ReplayWindow::ReplaysAccepted,
        };
        Ok(RouteWebhook { provider, secret, window })
    }

    /// The headers a delivery under `scheme` is read by: its signature's
    /// and its delivery id's, written in lowercase as a server's header
    /// map names them. A built server hands its route runner only these.
    pub fn header_names(scheme: &str) -> Vec<String> {
        WebhookProvider::from_slug(scheme)
            .map(|provider| provider.signature_headers().iter().copied().chain(provider.delivery_id_header()).map(str::to_ascii_lowercase).collect())
            .unwrap_or_default()
    }

    /// Check one delivery against the bytes that arrived, with `headers`
    /// as the request carried them (a header sent more than once keeps its
    /// first value). On success the handler may run.
    pub fn verify(
        &self,
        runtime: &Runtime,
        route: &str,
        headers: &BTreeMap<String, String>,
        body: &[u8],
        now_ms: u64,
    ) -> Result<(), WebhookRefusal> {
        let delivery = self
            .provider
            .delivery_id_header()
            .and_then(|name| headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)))
            .map(|(_, value)| value.clone());
        let outcome = verify_webhook(WebhookVerifyInputs::new(self.provider, headers, body, &self.secret, now_ms, self.window));
        let scheme = self.provider.slug();
        let refusal = match &outcome {
            WebhookVerificationOutcome::Verified => {
                runtime.emit_host_event(
                    "webhook.verified",
                    serde_json::json!({ "route": route, "scheme": scheme, "delivery_id": delivery }),
                );
                return Ok(());
            }
            WebhookVerificationOutcome::BadSignature => {
                WebhookRefusal { error: "webhook_signature_invalid", detail: "the signature does not match".to_string() }
            }
            WebhookVerificationOutcome::Malformed { reason } => {
                WebhookRefusal { error: "webhook_signature_invalid", detail: reason.clone() }
            }
            WebhookVerificationOutcome::Stale { .. } => {
                WebhookRefusal { error: "webhook_expired", detail: "the signed time is outside the route's window".to_string() }
            }
        };
        runtime.emit_host_event(
            "webhook.refused",
            serde_json::json!({ "route": route, "scheme": scheme, "delivery_id": delivery, "error": refusal.error }),
        );
        Err(refusal)
    }
}
