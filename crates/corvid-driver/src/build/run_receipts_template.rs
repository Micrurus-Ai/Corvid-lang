// The run receipts of a server `corvid build --target=server` makes, for a
// program with actions (`docs/proposals/run-receipts-on-a-built-server.md`).
// This file is a template, never compiled as part of corvid-driver:
// `run_receipts_render` fills each name between double underscores from the
// runtime's own constants and appends it to the generated server.
//
// The route runner checks the call, says it is admitted with the run's ID
// and who it is bound to, and goes on to run the action. This module keeps
// the run, answers the receipt, and answers `GET /runs/<run>` once a runner
// started in its check mode says the reader is the person who started it,
// as `corvid serve` answers it (`serve_cmd/action_runs.rs`).
#[allow(dead_code)]
mod runs {
    use super::{
        complete, failure_body, refusal_status, AppState, HandlerError, HandlerOutput, SignInEnvelope, SignInEnvelopeBody, ANSWER_EXIT, HANDLER, HANDLER_FAILED_DETAIL,
        HANDLER_NOT_STARTED_DETAIL, ROUTES,
    };
    use axum::extract::{Path, State};
    use axum::http::{HeaderMap, HeaderValue};
    use axum::response::Response;
    use std::collections::HashMap;
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    pub const STATUS_PATH: &str = "/runs/:run";
    pub const PROGRESS_PATH: &str = "/runs/:run/progress";
    pub const CANCEL_PATH: &str = "/runs/:run/cancel";
    const RUN_CHECK_ENV: &str = __RUN_CHECK_ENV__;
    const UNKNOWN_RUN: &str = __UNKNOWN_RUN__;
    const UNKNOWN_RUN_DETAIL: &str = __UNKNOWN_RUN_DETAIL__;
    const RETENTION_MS: u64 = __RETENTION_MS__;
    const ANSWER_KEPT_LIMIT_BYTES: usize = __ANSWER_KEPT_LIMIT_BYTES__;
    const ANSWER_NOT_KEPT: [&str; 2] = [__ANSWER_NOT_KEPT_BEFORE__, __ANSWER_NOT_KEPT_AFTER__];
    const RECEIPT: &str = __RECEIPT__;
    const RUN_HEADER: &str = "corvid-run";

    /// What the runner said when it admitted the run.
    #[derive(serde::Deserialize)]
    pub struct Admitted {
        run: String,
        actor: serde_json::Value,
        tenant: serde_json::Value,
    }

    /// One admitted run: the route of its action, who started it, and its
    /// result once it ended.
    struct Run {
        route: usize,
        actor: serde_json::Value,
        tenant: serde_json::Value,
        ended: Mutex<Option<Ended>>,
    }

    struct Ended {
        state: &'static str,
        status: u16,
        body: serde_json::Value,
        at_ms: u64,
    }

    fn runs() -> &'static Mutex<HashMap<String, Arc<Run>>> {
        static RUNS: OnceLock<Mutex<HashMap<String, Arc<Run>>>> = OnceLock::new();
        RUNS.get_or_init(Default::default)
    }

    fn now_ms() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map(|since| since.as_millis() as u64).unwrap_or(0)
    }

    /// Keep the run the runner of route `route` admitted, answer `202` with
    /// its receipt, and settle its result when `finished` ends.
    pub fn admitted(
        state: AppState,
        route: usize,
        admitted: Admitted,
        announced: Option<String>,
        finished: tokio::task::JoinHandle<Result<HandlerOutput, HandlerError>>,
        (method_text, path, request_id, started): (String, String, String, Instant),
    ) -> Response {
        let run = Arc::new(Run { route, actor: admitted.actor, tenant: admitted.tenant, ended: Mutex::new(None) });
        {
            let mut held = runs().lock().unwrap();
            let now = now_ms();
            held.retain(|_, kept| kept.ended.lock().unwrap().as_ref().map_or(true, |ended| now.saturating_sub(ended.at_ms) < RETENTION_MS));
            held.insert(admitted.run.clone(), run.clone());
        }
        tokio::spawn(async move {
            let output = finished.await.unwrap_or_else(|error| Err(HandlerError::Spawn(error.to_string())));
            let (status, body) = result(output);
            let state = if status >= 400 { "failed" } else { "succeeded" };
            *run.ended.lock().unwrap() = Some(Ended { state, status, body, at_ms: now_ms() });
        });
        let id = &admitted.run;
        let mut response = complete(state, &method_text, &path, 202, "application/json", RECEIPT.replace("__RUN__", id), request_id, started);
        let headers = response.headers_mut();
        if let Ok(location) = HeaderValue::from_str(&format!("/runs/{id}")) {
            headers.insert(axum::http::header::LOCATION, location);
        }
        if let Some(value) = announced.and_then(|run| HeaderValue::from_str(&run).ok()) {
            headers.insert(RUN_HEADER, value);
        }
        private(headers);
        response
    }

    /// A finished run's result: the status and body its ordinary reply
    /// would have carried, as `corvid serve` keeps them.
    fn result(output: Result<HandlerOutput, HandlerError>) -> (u16, serde_json::Value) {
        let failure = |error: &str, detail: &str| serde_json::from_str(&failure_body(error, detail)).unwrap_or_default();
        match output {
            Ok(out) if out.status_success => (out.returned_error.unwrap_or(200), kept(out.stdout.as_bytes())),
            Ok(out) if out.code == Some(ANSWER_EXIT) => match serde_json::from_str::<SignInEnvelope>(out.stdout.trim()) {
                Ok(envelope) => {
                    let body = match envelope.body {
                        SignInEnvelopeBody::Json(value) => value,
                        SignInEnvelopeBody::Text(text) | SignInEnvelopeBody::Html(text) => kept(text.as_bytes()),
                        _ => serde_json::Value::String(String::new()),
                    };
                    (envelope.status, body)
                }
                Err(_) => (500, failure("handler_failed", HANDLER_FAILED_DETAIL)),
            },
            Ok(out) => match refusal_status(out.code) {
                Some(status) => (status, kept(out.stdout.trim().as_bytes())),
                None => (500, failure("handler_failed", HANDLER_FAILED_DETAIL)),
            },
            Err(HandlerError::TimedOut(_)) | Err(HandlerError::Spawn(_)) => (500, failure("handler_spawn_failed", HANDLER_NOT_STARTED_DETAIL)),
        }
    }

    /// An answer as a run keeps it: up to its limit as JSON (or as text
    /// when it is not JSON), and past it said not kept, with its size, as
    /// `corvid_runtime::kept_answer` keeps it.
    fn kept(bytes: &[u8]) -> serde_json::Value {
        if bytes.len() <= ANSWER_KEPT_LIMIT_BYTES {
            return serde_json::from_slice(bytes).unwrap_or_else(|_| serde_json::Value::String(String::from_utf8_lossy(bytes).into_owned()));
        }
        const MB: u64 = 1024 * 1024;
        let size = bytes.len() as u64;
        let tenths = size.saturating_mul(10).div_ceil(MB);
        let said = format!("{}{}.{}{}", ANSWER_NOT_KEPT[0], tenths / 10, tenths % 10, ANSWER_NOT_KEPT[1]);
        serde_json::json!({ "answer_not_kept": said, "answer_bytes": size })
    }

    /// `GET /runs/<run>`: the run's state, and its result once it ended,
    /// to the person who started it.
    pub async fn status(State(state): State<AppState>, Path(id): Path<String>, headers: HeaderMap) -> Response {
        let started = Instant::now();
        let request_id = super::request_id();
        let path = format!("/runs/{id}");
        let run = runs().lock().unwrap().get(&id).cloned();
        let readable = match run {
            Some(run) => match reader_is_starter(&run, &headers, "read").await {
                Checked::Starter => Some(run),
                Checked::Other => None,
                // A caller the action's policy refuses is told so, as
                // `corvid serve` tells them.
                Checked::Refused(status, body) => return complete(state, "GET", &path, status, "application/json", body, request_id, started),
            },
            None => None,
        };
        let Some(run) = readable else {
            let body = serde_json::json!({ "error": UNKNOWN_RUN, "detail": UNKNOWN_RUN_DETAIL }).to_string();
            let mut response = complete(state, "GET", &path, 404, "application/json", body, request_id, started);
            private(response.headers_mut());
            return response;
        };
        let action = ROUTES[run.route].1.strip_prefix("/actions/").unwrap_or(ROUTES[run.route].1);
        let mut body = serde_json::Map::new();
        body.insert("run".into(), serde_json::Value::String(id.clone()));
        let ended = run.ended.lock().unwrap();
        body.insert("state".into(), serde_json::Value::String(ended.as_ref().map_or("running", |ended| ended.state).to_string()));
        body.insert("groups".into(), serde_json::Value::Array(Vec::new()));
        if let Some(ended) = ended.as_ref() {
            body.insert("result".into(), serde_json::json!({ "status": ended.status, "body": ended.body }));
        }
        body.insert("action".into(), serde_json::Value::String(action.to_string()));
        drop(ended);
        let mut response = complete(state, "GET", &path, 200, "application/json", serde_json::Value::Object(body).to_string(), request_id, started);
        private(response.headers_mut());
        response
    }

    /// Whether the caller of `headers` may `check` (read or cancel) `run`:
    /// a runner checks them against the action's policy, through their
    /// session or an assistant's grant, and they are the person in the
    /// tenant who started it.
    async fn reader_is_starter(run: &Run, headers: &HeaderMap, check: &'static str) -> Checked {
        let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).map(str::to_string);
        let credentials = serde_json::json!({
            "cookie": header("cookie"),
            "csrf_header": header("x-csrf-token"),
            "bearer": super::grant_bearer(headers),
        })
        .to_string();
        let route = run.route;
        let checked = tokio::task::spawn_blocking(move || {
            let mut child = Command::new(HANDLER)
                .env("CORVID_ROUTE", route.to_string())
                .env("CORVID_ROUTE_PATH", "{}")
                .env("CORVID_ROUTE_QUERY", "")
                .env(RUN_CHECK_ENV, check)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .ok()?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = writeln!(stdin, "{credentials}");
            }
            let out = child.wait_with_output().ok()?;
            if let Some(status) = refusal_status(out.status.code()) {
                return Some(Err((status, String::from_utf8_lossy(&out.stdout).trim().to_string())));
            }
            if !out.status.success() {
                return None;
            }
            let caller: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
            Some(Ok((caller["actor"].clone(), caller["tenant"].clone())))
        })
        .await
        .ok()
        .flatten();
        match checked {
            Some(Ok((actor, tenant))) if actor == run.actor && tenant == run.tenant => Checked::Starter,
            Some(Err((status, body))) => Checked::Refused(status, body),
            _ => Checked::Other,
        }
    }

    /// What a check of a run's reader found.
    enum Checked {
        /// The person in the tenant who started the run.
        Starter,
        /// Anyone else, or a check that could not be made: no such run.
        Other,
        /// The action's policy refused the caller, with its answer.
        Refused(u16, String),
    }

    /// `GET /runs/<run>/progress`, which a built server does not follow
    /// yet: refused by name, never answered as something else.
    pub async fn progress_not_built(State(state): State<AppState>, Path(id): Path<String>) -> Response {
        not_built(state, "GET", format!("/runs/{id}/progress"), "a built server gives run receipts and reads a run at `/runs/<run>`; following its progress at `/runs/<run>/progress` is given under `corvid serve` only for now")
    }

    /// `POST /runs/<run>/cancel`, which a built server does not carry out
    /// yet: refused by name.
    pub async fn cancel_not_built(State(state): State<AppState>, Path(id): Path<String>) -> Response {
        not_built(state, "POST", format!("/runs/{id}/cancel"), "a built server gives run receipts and reads a run at `/runs/<run>`; cancelling a run is given under `corvid serve` only for now")
    }

    fn not_built(state: AppState, method: &str, path: String, detail: &str) -> Response {
        let body = serde_json::json!({ "error": "run_receipts_not_built", "detail": detail }).to_string();
        let mut response = complete(state, method, &path, 501, "application/json", body, super::request_id(), Instant::now());
        private(response.headers_mut());
        response
    }

    fn private(headers: &mut HeaderMap) {
        headers.insert(axum::http::header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    }
}
