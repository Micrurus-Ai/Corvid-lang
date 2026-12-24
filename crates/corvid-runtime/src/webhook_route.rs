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
//! [`RouteWebhook::check`] says what to record and records nothing
//! itself (`docs/proposals/a-webhook-check-is-traced-alike.md`): a
//! verified delivery is recorded as `webhook.verified` in the run that
//! handles it ([`VerifiedDelivery::record`]), and a refused one, which is
//! not a run, in the day's bounded record in the traces directory
//! (`crate::refused_deliveries`). Both carry the route, the scheme and the
//! provider's delivery id where its headers carry one. Neither the secret,
//! the signature nor the payload is ever recorded, and no refusal says
//! any of them.

use corvid_connector_runtime::{
    verify_webhook, ReplayWindow, WebhookProvider, WebhookVerificationOutcome, WebhookVerifyInputs,
};
use corvid_crypto::Secret;
use std::collections::BTreeMap;

use crate::refused_deliveries::RefusedDelivery;
use crate::Runtime;

/// A verified route's scheme, secret and window, resolved at startup.
pub struct RouteWebhook {
    provider: WebhookProvider,
    secret: Secret,
    window: ReplayWindow,
}

/// Why a delivery was refused: the public error code and its sentence,
/// and what the day's record keeps about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebhookRefusal {
    pub error: &'static str,
    pub detail: String,
    pub recorded: RefusedDelivery,
}

/// A delivery whose signature verified, and what its run records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedDelivery {
    pub route: String,
    pub scheme: &'static str,
    pub delivery_id: Option<String>,
}

/// The event a verified delivery's run records.
pub const VERIFIED_EVENT: &str = "webhook.verified";

impl VerifiedDelivery {
    /// Record the check in the run that handles the delivery, directly
    /// after its `route.request` and before the handler does anything.
    pub fn record(&self, run: &Runtime) {
        run.emit_host_event(
            VERIFIED_EVENT,
            serde_json::json!({ "route": self.route, "scheme": self.scheme, "delivery_id": self.delivery_id }),
        );
    }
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
        // The signing secret is the server's configuration, not a read
        // the program makes, so no run records it: `corvid serve` reads it
        // once at startup, outside any run, and a built server's route
        // runner, which loads it for each delivery, records it the same,
        // not at all. A run's first events are its request and the check.
        let read = runtime.secrets.read_env(clause.secret.clone()).map_err(|error| error.to_string())?;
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

    /// Check one delivery and record its outcome on `runtime`, as
    /// `corvid serve` has until it records by [`Self::check`]: a refusal
    /// as `webhook.refused` there too. Its server runtime's events reach
    /// no trace file.
    pub fn verify(
        &self,
        runtime: &Runtime,
        route: &str,
        headers: &BTreeMap<String, String>,
        body: &[u8],
        now_ms: u64,
    ) -> Result<(), WebhookRefusal> {
        match self.check(route, headers, body, now_ms) {
            Ok(verified) => {
                verified.record(runtime);
                Ok(())
            }
            Err(refused) => {
                let recorded = &refused.recorded;
                runtime.emit_host_event(
                    crate::refused_deliveries::REFUSED_EVENT,
                    recorded.payload(),
                );
                Err(refused)
            }
        }
    }

    /// Check one delivery against the bytes that arrived, with `headers`
    /// as the request carried them (a header sent more than once keeps its
    /// first value). On success the handler may run. Records nothing: the
    /// caller records the outcome where it belongs.
    pub fn check(
        &self,
        route: &str,
        headers: &BTreeMap<String, String>,
        body: &[u8],
        now_ms: u64,
    ) -> Result<VerifiedDelivery, WebhookRefusal> {
        let delivery = self
            .provider
            .delivery_id_header()
            .and_then(|name| headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)))
            .map(|(_, value)| value.clone());
        let outcome = verify_webhook(WebhookVerifyInputs::new(self.provider, headers, body, &self.secret, now_ms, self.window));
        let scheme = self.provider.slug();
        let (error, detail) = match &outcome {
            WebhookVerificationOutcome::Verified => {
                return Ok(VerifiedDelivery { route: route.to_string(), scheme, delivery_id: delivery });
            }
            WebhookVerificationOutcome::BadSignature => ("webhook_signature_invalid", "the signature does not match".to_string()),
            WebhookVerificationOutcome::Malformed { reason } => ("webhook_signature_invalid", reason.clone()),
            WebhookVerificationOutcome::Stale { .. } => ("webhook_expired", "the signed time is outside the route's window".to_string()),
        };
        let recorded = RefusedDelivery { route: route.to_string(), scheme: scheme.to_string(), delivery_id: delivery, error };
        Err(WebhookRefusal { error, detail, recorded })
    }
}
