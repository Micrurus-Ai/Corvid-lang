//! Verified webhook routes in `corvid serve` (verified webhooks, B16).
//! The check itself is `corvid_runtime::webhook_route`, which a built
//! server's route runner calls too; this is serve's request side of it.
//!
//! A route declared `verified <scheme>(secret: "<NAME>", within: ...)`
//! is a provider's signed call. Its secret is read once at startup, and
//! a missing or unusable one refuses to start, as a connector credential
//! does. Each request's signature is checked over the exact bytes that
//! arrived, by `corvid-connector-runtime`'s verifier, before the body is
//! decoded, any policy runs or the handler sees anything; a request that
//! fails is answered 401 and never reaches the program.
//!
//! What is recorded is what a built server records
//! (`docs/proposals/a-webhook-check-is-traced-alike.md`): a verified
//! delivery's check as `webhook.verified` in the run that handles it,
//! directly after its `route.request` (the caller records it there with
//! `VerifiedDelivery::record`), and a refused delivery, which is not a
//! run, as one line in the day's bounded record of refused deliveries in
//! the traces directory (`corvid_runtime::refused_deliveries`). Neither
//! the secret, the signature nor the payload is ever recorded.

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use std::collections::BTreeMap;

use super::request_traces::RequestTraces;

pub(super) use corvid_runtime::webhook_route::{RouteWebhook, VerifiedDelivery};

/// Check one delivery, as `corvid_runtime::webhook_route` checks it for
/// both servers. A verified delivery comes back for the request's run to
/// record. A refused one is recorded in the day's record under `traces`,
/// when the program records its requests, and answered with serve's 401,
/// its error and sentence.
pub(super) fn check(
    webhook: &RouteWebhook,
    traces: Option<&RequestTraces>,
    route: &str,
    headers: &HeaderMap,
    body: &[u8],
    now_ms: u64,
) -> Result<VerifiedDelivery, Response> {
    webhook.check(route, &header_map(headers), body, now_ms).map_err(|refused| {
        if let Some(traces) = traces {
            traces.record_refused_delivery(&refused.recorded);
        }
        (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": refused.error, "detail": refused.detail }))).into_response()
    })
}

/// The request's headers as the verifier reads them. A header sent more
/// than once keeps its first value: a signature must still verify, so an
/// extra copy gains a sender nothing.
fn header_map(headers: &HeaderMap) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for (name, value) in headers {
        if let Ok(value) = value.to_str() {
            map.entry(name.as_str().to_string()).or_insert_with(|| value.to_string());
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use corvid_connector_runtime::WebhookProvider;

    /// The checker's schemes (`corvid_types::webhook`) and the
    /// verifier's (`corvid-connector-runtime`) are two lists because
    /// neither crate can depend on the other. They must name the same
    /// schemes, agree on which sign a time, and document the same
    /// headers, or a route could compile that the server cannot verify.
    #[test]
    fn the_checker_and_the_verifier_know_the_same_schemes() {
        let checker: Vec<_> = corvid_types::webhook::SCHEMES
            .iter()
            .map(|scheme| (scheme.name, scheme.signs_time, scheme.signature_headers.to_vec()))
            .collect();
        let verifier: Vec<_> = WebhookProvider::ALL
            .iter()
            .map(|provider| (provider.slug(), provider.signs_time(), provider.signature_headers().to_vec()))
            .collect();
        assert_eq!(checker, verifier);
    }
}
