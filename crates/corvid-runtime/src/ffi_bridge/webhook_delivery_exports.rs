//! A verified route's delivery in a built server's route runner
//! (`docs/proposals/built-servers-serve-verified-webhooks.md`).
//!
//! The runner checks the provider's signature over the exact bytes its
//! server hands it on standard input, before the body is decoded or the
//! handler runs, with the check `corvid serve` makes
//! (`crate::webhook_route`). The server hands over only the headers the
//! route's scheme reads, as [`ROUTE_HEADERS_ENV`]. A delivery that fails
//! is answered with serve's 401 body and [`super::UNAUTHENTICATED_EXIT`].
//!
//! The server's check at start ([`WEBHOOKS_CHECK_ENV`]) loads every
//! verified route's secret, so a server whose secret is missing or cannot
//! key its scheme refuses to start, by serve's sentence.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::webhook_route::RouteWebhook;

/// The headers a verified route's scheme reads, as a JSON object of name
/// to value, which the server sets for each delivery.
pub const ROUTE_HEADERS_ENV: &str = "CORVID_ROUTE_HEADERS";

/// Set to `1` by the server's check at start: load every verified route's
/// secret and end the run.
pub const WEBHOOKS_CHECK_ENV: &str = "CORVID_WEBHOOKS_CHECK";

/// A route's `verified` clause, as the compiler writes it in the runner's
/// table from the program's `IrWebhookVerification`.
#[derive(Deserialize)]
pub(super) struct VerifiedEntry {
    scheme: String,
    secret: String,
    #[serde(default)]
    window_secs: Option<u64>,
}

impl VerifiedEntry {
    fn load(&self, label: &str) -> Result<RouteWebhook, String> {
        let clause = corvid_ir::IrWebhookVerification {
            scheme: self.scheme.clone(),
            secret: self.secret.clone(),
            window_secs: self.window_secs,
        };
        RouteWebhook::from_clause(&format!("route `{label}`"), &clause, &runtime())
    }
}

/// The verified body, kept for the route's `body` once checked.
static VERIFIED_BODY: OnceLock<Vec<u8>> = OnceLock::new();

/// The line with a form delivery's media type, which the server writes
/// before the body and the provider did not sign.
static MEDIA_TYPE_LINE: OnceLock<String> = OnceLock::new();

fn runtime() -> std::sync::Arc<crate::Runtime> {
    super::state::bridge_if_initialized()
        .map(|bridge| bridge.corvid_runtime())
        .unwrap_or_else(|| super::route_runner_exports::stop("internal compiler error: a route runner checked a delivery before its runtime started".into()))
}

/// Check the delivery the server handed over against the route's clause.
/// On success the body is kept for [`verified_body`]; otherwise serve's
/// 401 is printed and the run ends. A route that reads a `form` is handed
/// its media type on a line of its own first ([`media_type_line`]), which
/// is no part of the bytes the provider signed.
pub(super) fn verify_delivery(label: &str, entry: &VerifiedEntry, form: bool) {
    let webhook = entry.load(label).unwrap_or_else(|reason| super::route_runner_exports::stop(reason));
    if form {
        let _ = MEDIA_TYPE_LINE.set(super::route_runner_exports::read_media_type_line());
    }
    let mut body = Vec::new();
    use std::io::Read;
    std::io::stdin()
        .read_to_end(&mut body)
        .unwrap_or_else(|error| super::route_runner_exports::stop(format!("the request's body could not be read: {error}")));
    let headers: BTreeMap<String, String> = match std::env::var(ROUTE_HEADERS_ENV) {
        Ok(text) => serde_json::from_str(&text)
            .unwrap_or_else(|error| super::route_runner_exports::stop(format!("{ROUTE_HEADERS_ENV} is not an object of headers: {error}"))),
        Err(_) => BTreeMap::new(),
    };
    let route = label.split_once(' ').map_or(label, |(_, path)| path);
    let run = runtime();
    match webhook.check(route, &headers, &body, super::route_runner_exports::now_ms()) {
        Ok(verified) => verified.record(&run),
        Err(refused) => {
            record_refusal(&run, &refused.recorded);
            println!("{}", serde_json::json!({ "error": refused.error, "detail": refused.detail }));
            use std::io::Write;
            let _ = std::io::stdout().flush();
            super::process_end::end_process(super::UNAUTHENTICATED_EXIT)
        }
    }
    let _ = VERIFIED_BODY.set(body);
}

/// Record a refused delivery as `corvid serve` records one: not as a run,
/// but as a line in the day's bounded record in the program's traces
/// directory (`crate::refused_deliveries`), and this run's own trace is
/// removed. When an operator named the one file to record this run in
/// (`CORVID_TRACE_PATH`), there is no directory to keep a day's record
/// in, so the refusal stays in that file. With no traces, nothing is
/// recorded.
fn record_refusal(run: &crate::Runtime, refused: &crate::refused_deliveries::RefusedDelivery) {
    let tracer = run.tracer();
    if !tracer.is_enabled() {
        return;
    }
    if super::trace_path_from_env().is_some() {
        run.emit_host_event(
            crate::refused_deliveries::REFUSED_EVENT,
            refused.payload(),
        );
        return;
    }
    let Some(dir) = tracer.path().parent() else { return };
    if let Err(error) = crate::refused_deliveries::record(dir, refused, corvid_trace_schema::WRITER_NATIVE, std::time::SystemTime::now()) {
        say!("corvid: a refused webhook delivery could not be recorded in {}: {error}", dir.display());
    }
    super::state::not_a_run();
}

/// The line with a verified form delivery's media type, read as the
/// delivery was checked.
pub(super) fn media_type_line() -> Option<&'static str> {
    MEDIA_TYPE_LINE.get().map(String::as_str)
}

/// The body a verified route's delivery carried, once checked.
pub(super) fn verified_body() -> Option<&'static [u8]> {
    VERIFIED_BODY.get().map(Vec::as_slice)
}

/// At the server's check at start, load each verified route's secret,
/// and end the run: 0 when every one loads, else 1 with the reason.
pub(super) fn check_when_asked<'a>(routes: impl Iterator<Item = (&'a str, Option<&'a VerifiedEntry>)>) {
    if std::env::var(WEBHOOKS_CHECK_ENV).ok().as_deref() != Some("1") {
        return;
    }
    super::state::not_a_run();
    for (label, entry) in routes {
        if let Some(entry) = entry {
            if let Err(reason) = entry.load(label) {
                say!("corvid: {reason}");
                super::process_end::end_process(1);
            }
        }
    }
    super::process_end::end_process(0)
}
