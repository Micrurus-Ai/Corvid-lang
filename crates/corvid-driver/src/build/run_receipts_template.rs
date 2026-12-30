// The run receipts of a server `corvid build --target=server` makes, for a
// program with actions (`docs/proposals/run-receipts-on-a-built-server.md`).
// This file is a template, never compiled as part of corvid-driver:
// `run_receipts_render` fills each name between double underscores from the
// runtime's own constants and appends it to the generated server.
//
// The route runner checks the call, says it is admitted with the run's ID
// and who it is bound to, and goes on to run the action, writing each
// snapshot of its fan-out's progress as it changes. This module keeps the
// run and its latest snapshot, answers the receipt, and answers
// `GET /runs/<run>` and the progress stream at `GET /runs/<run>/progress`
// once a runner started in its check mode says the reader is the person
// who started it, as `corvid serve` answers them
// (`serve_cmd/action_runs.rs`). The runner's standard input stays open
// after the call's body, and `POST /runs/<run>/cancel` writes the cancel
// line on it, so the run stops at its next call.
#[allow(dead_code)]
mod runs {
    use super::{
        complete, failure_body, refusal_status, AppState, HandlerError, HandlerOutput, SignInEnvelope, SignInEnvelopeBody, ANSWER_EXIT, handler_command, HANDLER_FAILED_DETAIL,
        HANDLER_NOT_STARTED_DETAIL, ROUTES,
    };
    use axum::extract::{Path, State};
    use axum::http::{HeaderMap, HeaderValue};
    use axum::response::Response;
    use std::collections::HashMap;
    use std::io::Write;
    use std::process::Stdio;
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
    // A run's states, in the words `corvid_runtime::run_progress::RunState::word` gives.
    const RUNNING: &str = __RUNNING__;
    const SUCCEEDED: &str = __SUCCEEDED__;
    const RETURNED: &str = __RETURNED__;
    const FAILED: &str = __FAILED__;
    const CANCELLED: &str = __CANCELLED__;
    const RECEIPT: &str = __RECEIPT__;
    const PROGRESS_EVENT: &str = __PROGRESS_EVENT__;
    const ACCESS_RECHECK_MS: u64 = __ACCESS_RECHECK_MS__;
    const CANCEL_LINE: &str = __CANCEL_LINE__;
    const CANCELLED_STATUS: u16 = __CANCELLED_STATUS__;
    const CANCELLED_RESULT: &str = __CANCELLED_RESULT__;
    const RUN_HEADER: &str = "corvid-run";
    const STREAM_CHUNK: &str = __STREAM_CHUNK__;
    const STREAM_COMPLETED: &str = __STREAM_COMPLETED__;
    const STREAM_FAILED: &str = __STREAM_FAILED__;
    const ITEMS_KEPT_LIMIT_BYTES: usize = __ITEMS_KEPT_LIMIT_BYTES__;
    const ITEMS_NOT_KEPT: &str = __ITEMS_NOT_KEPT__;
    const STREAM_ENDED_UNSAID: &str = __STREAM_ENDED_UNSAID__;
    // The word a streamed run's result says it ended with, as the runtime
    // writes it (`streamed_result::ENDED_COMPLETED`, `ENDED_FAILED`).
    const ENDED_COMPLETED: &str = __ENDED_COMPLETED__;
    const ENDED_FAILED: &str = __ENDED_FAILED__;

    /// What the runner said when it admitted the run.
    #[derive(serde::Deserialize)]
    pub struct Admitted {
        run: String,
        actor: serde_json::Value,
        tenant: serde_json::Value,
    }

    /// One admitted run: the route of its action, who started it, its
    /// latest snapshot, and its result once it ended.
    struct Run {
        route: usize,
        actor: serde_json::Value,
        tenant: serde_json::Value,
        progress: Progress,
        canceller: Arc<Canceller>,
        ended: Mutex<Option<Ended>>,
    }

    /// The way to a run's runner for its person's cancel: the runner's
    /// standard input, held once the call's body is written, and whether
    /// the person asked.
    pub struct Canceller {
        /// Whether the runner was told the body's length, so it reads past
        /// the body for the cancel. Only then is the input held open.
        listens: bool,
        held: Mutex<(Option<std::process::ChildStdin>, bool)>,
    }

    impl Canceller {
        pub fn new(listens: bool) -> Arc<Canceller> {
            Arc::new(Canceller { listens, held: Mutex::new((None, false)) })
        }

        /// Whether the runner reads its input past the call's body.
        pub fn listens(&self) -> bool {
            self.listens
        }

        /// The runner's input, once the call's body is written: held, and
        /// a cancel asked for meanwhile written at once.
        pub fn hold(&self, mut input: std::process::ChildStdin) {
            let mut held = self.held.lock().unwrap();
            if held.1 {
                let _ = writeln!(input, "{CANCEL_LINE}");
                let _ = input.flush();
            }
            held.0 = Some(input);
        }

        /// Ask the run to stop: the cancel line, written now if the input
        /// is held, or as soon as it is.
        fn cancel(&self) {
            let mut held = self.held.lock().unwrap();
            held.1 = true;
            if let Some(input) = held.0.as_mut() {
                let _ = writeln!(input, "{CANCEL_LINE}");
                let _ = input.flush();
            }
        }

        fn asked(&self) -> bool {
            self.held.lock().unwrap().1
        }

        /// The run ended: its input is let go.
        fn release(&self) {
            self.held.lock().unwrap().0 = None;
        }
    }

    /// A run's latest snapshot, as its runner wrote it: its `id`, `state`
    /// and `groups`.
    pub type Progress = Arc<tokio::sync::watch::Sender<serde_json::Value>>;

    /// A run's progress before its runner reports any: running, with no
    /// group yet, as a run under `corvid serve` starts.
    pub fn new_progress() -> Progress {
        Arc::new(tokio::sync::watch::Sender::new(serde_json::json!({ "id": 0, "state": RUNNING, "groups": [] })))
    }

    /// The runner reported `snapshot`: kept when it is newer than the one
    /// held.
    pub fn progressed(progress: &Progress, snapshot: serde_json::Value) {
        progress.send_if_modified(|held| {
            let newer = snapshot["id"].as_u64() > held["id"].as_u64();
            if newer {
                *held = snapshot;
            }
            newer
        });
    }

    /// What a run hears of the stream its action answers, as the runner
    /// writes it: the items it keeps for its result, up to what a run keeps,
    /// how many were sent, and how the stream ended, as
    /// `corvid_runtime::streamed_result` keeps them under `corvid serve`.
    pub struct StreamHeard {
        /// `None` once the items outgrew what a run keeps.
        items: Option<Vec<serde_json::Value>>,
        bytes: usize,
        sent: u64,
        /// The event being read, and the stream's last one.
        event: String,
        last: String,
        /// Why a stream that failed failed, in its own words.
        detail: Option<String>,
        line: Vec<u8>,
    }

    pub type Heard = Arc<Mutex<StreamHeard>>;

    impl StreamHeard {
        pub fn new() -> Heard {
            Arc::new(Mutex::new(StreamHeard { items: Some(Vec::new()), bytes: 0, sent: 0, event: String::new(), last: String::new(), detail: None, line: Vec::new() }))
        }

        /// Hear `bytes` of the stream, line by line.
        pub fn hear(&mut self, bytes: &[u8]) {
            for byte in bytes {
                if *byte != b'\n' {
                    self.line.push(*byte);
                    continue;
                }
                let line = String::from_utf8_lossy(&std::mem::take(&mut self.line)).into_owned();
                if let Some(name) = line.strip_prefix("event: ") {
                    self.event = name.to_string();
                    self.last = name.to_string();
                } else if let Some(data) = line.strip_prefix("data: ") {
                    let value: serde_json::Value = serde_json::from_str(data).unwrap_or_else(|_| serde_json::Value::String(data.to_string()));
                    if self.event == STREAM_CHUNK {
                        self.sent += 1;
                        self.keep(value);
                    } else if self.event == STREAM_FAILED {
                        self.detail = value["detail"].as_str().map(str::to_string);
                    }
                }
            }
        }

        fn keep(&mut self, item: serde_json::Value) {
            let Some(items) = self.items.as_mut() else { return };
            let encoded = item.to_string().len() + 1;
            if self.bytes + encoded > ITEMS_KEPT_LIMIT_BYTES {
                self.items = None;
                return;
            }
            self.bytes += encoded;
            items.push(item);
        }

        /// How the stream ended, as a run's state, and its result: the
        /// items kept, how many were sent, and how it ended. One whose end
        /// was never heard did not complete, so it failed. `None` when no
        /// stream opened.
        fn finish(&self) -> Option<(&'static str, serde_json::Value)> {
            if self.last.is_empty() {
                return None;
            }
            let mut result = serde_json::Map::new();
            match &self.items {
                Some(items) => {
                    result.insert("items".into(), serde_json::Value::Array(items.clone()));
                }
                None => {
                    result.insert("items_not_kept".into(), ITEMS_NOT_KEPT.into());
                }
            }
            result.insert("items_sent".into(), self.sent.into());
            let (state, word, detail) = if self.last == STREAM_COMPLETED {
                (SUCCEEDED, ENDED_COMPLETED, None)
            } else if self.last == STREAM_FAILED {
                (FAILED, ENDED_FAILED, Some(self.detail.clone().unwrap_or_default()))
            } else {
                (FAILED, ENDED_FAILED, Some(STREAM_ENDED_UNSAID.to_string()))
            };
            result.insert("ended".into(), word.into());
            if let Some(detail) = detail {
                result.insert("detail".into(), detail.into());
            }
            Some((state, serde_json::Value::Object(result)))
        }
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
        (progress, canceller, heard): (Progress, Arc<Canceller>, Option<Heard>),
        finished: tokio::task::JoinHandle<Result<HandlerOutput, HandlerError>>,
        (method_text, path, request_id, started): (String, String, String, Instant),
    ) -> Response {
        let run = Arc::new(Run { route, actor: admitted.actor, tenant: admitted.tenant, progress, canceller, ended: Mutex::new(None) });
        {
            let mut held = runs().lock().unwrap();
            let now = now_ms();
            held.retain(|_, kept| kept.ended.lock().unwrap().as_ref().map_or(true, |ended| now.saturating_sub(ended.at_ms) < RETENTION_MS));
            held.insert(admitted.run.clone(), run.clone());
        }
        tokio::spawn(async move {
            let output = finished.await.unwrap_or_else(|error| Err(HandlerError::Spawn(error.to_string())));
            let returned = matches!(&output, Ok(out) if out.status_success && out.returned_error.is_some());
            let (status, body) = result(output);
            run.canceller.release();
            // An action that answered a stream ends with its stream, as under
            // `corvid serve`: one its person stopped part-way ends cancelled.
            // A runner that stopped before its stream opened (a refusal, a
            // failure) is answered as any run's; one whose stream opened
            // ends as its stream did, however the runner then exited.
            let streamed = heard.and_then(|heard| heard.lock().unwrap().finish());
            // A run its person asked to stop that did not finish first ends
            // cancelled, by the rule `corvid serve` ends one by; one that
            // finished first keeps its result. An action that answered with
            // one of its declared errors did what it was written to do: it
            // ends returned, not failed, as on `corvid serve`. A stream that
            // opened ends as its stream did, as `corvid serve` ends one: an
            // error after it opened is the stream failing, so only a
            // declared error returned before any stream opened ends returned.
            let (state, status, body) = if let Some((ended, body)) = streamed {
                if ended == SUCCEEDED {
                    (SUCCEEDED, 200, body)
                } else if run.canceller.asked() {
                    (CANCELLED, CANCELLED_STATUS, serde_json::from_str(CANCELLED_RESULT).unwrap_or_default())
                } else {
                    (FAILED, 200, body)
                }
            } else if status >= 400 && run.canceller.asked() {
                (CANCELLED, CANCELLED_STATUS, serde_json::from_str(CANCELLED_RESULT).unwrap_or_default())
            } else if returned {
                (RETURNED, status, body)
            } else if status >= 400 {
                (FAILED, status, body)
            } else {
                (SUCCEEDED, status, body)
            };
            *run.ended.lock().unwrap() = Some(Ended { state, status, body, at_ms: now_ms() });
            // The final snapshot goes out after the result is kept, so a
            // follower told the run ended reads its result at once. The
            // runner wrote every change before it ended.
            run.progress.send_modify(|held| {
                let next = held["id"].as_u64().unwrap_or(0) + 1;
                held["id"] = serde_json::json!(next);
                held["state"] = serde_json::json!(state);
            });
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
            Err(HandlerError::TimedOut(_)) | Err(HandlerError::CallerLeft(_)) | Err(HandlerError::Spawn(_)) => (500, failure("handler_spawn_failed", HANDLER_NOT_STARTED_DETAIL)),
            // A body cut short as too slow is answered as both servers
            // answer it.
            Err(HandlerError::BodyTooSlow(_)) => (408, failure(super::read_bounds::BODY_TOO_SLOW_ERROR, super::read_bounds::BODY_TOO_SLOW_DETAIL)),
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
        let run = match reachable(&state, &id, &headers, ("GET", &path, "read"), &request_id, started).await {
            Ok(run) => run,
            Err(refused) => return refused,
        };
        let mut response = complete(state, "GET", &path, 200, "application/json", status_body(&id, &run), request_id, started);
        private(response.headers_mut());
        response
    }

    /// What a status read of run `id` answers: its snapshot, its action,
    /// and its result once it ended.
    fn status_body(id: &str, run: &Run) -> String {
        let action = ROUTES[run.route].1.strip_prefix("/actions/").unwrap_or(ROUTES[run.route].1);
        let mut body = snapshot(id, &run.progress.borrow());
        if let Some(ended) = run.ended.lock().unwrap().as_ref() {
            body.insert("result".into(), serde_json::json!({ "status": ended.status, "body": ended.body }));
        }
        body.insert("action".into(), serde_json::Value::String(action.to_string()));
        serde_json::Value::Object(body).to_string()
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
        let question = format!(r#"{{"route":{},"check":"{}","call":{}}}"#, run.route, check, credentials);
        let checked = tokio::task::spawn_blocking(move || {
            let answer = ask_checker(&question)?;
            if let Some(status) = answer["refused"].as_u64().and_then(|status| u16::try_from(status).ok()) {
                return Some(Err((status, answer["body"].as_str().unwrap_or_default().to_string())));
            }
            if answer.get("actor").is_none() {
                return None;
            }
            Some(Ok((answer["actor"].clone(), answer["tenant"].clone())))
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

    /// The runner the server keeps to answer who may read or cancel a run,
    /// check after check, in place of starting one for each check: a read
    /// cost a process, and an open progress stream re-checks every second.
    /// It runs the same check a runner started for one check runs
    /// (`run_check_exports::serve_when_asked`), reading the session store
    /// afresh each time, so a revoked session is refused at once.
    struct Checker {
        child: std::process::Child,
        input: std::process::ChildStdin,
        output: std::io::BufReader<std::process::ChildStdout>,
    }

    static CHECKER: Mutex<Option<Checker>> = Mutex::new(None);

    fn start_checker() -> Option<Checker> {
        let mut child = handler_command().and_then(|mut command| command
            .env(RUN_CHECK_ENV, "serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn())
            .ok()?;
        let input = child.stdin.take()?;
        let output = std::io::BufReader::new(child.stdout.take()?);
        Some(Checker { child, input, output })
    }

    /// The kept runner's answer to `question`, starting it when there is
    /// none, and once more when the one there has stopped. Checks take
    /// turns; each is a read of the session store.
    fn ask_checker(question: &str) -> Option<serde_json::Value> {
        use std::io::BufRead;
        let mut held = CHECKER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for _ in 0..2 {
            if held.is_none() {
                *held = start_checker();
            }
            let checker = held.as_mut()?;
            let mut line = String::new();
            let asked = writeln!(checker.input, "{question}").and_then(|()| checker.input.flush()).is_ok();
            if asked && checker.output.read_line(&mut line).is_ok_and(|read| read > 0) {
                return serde_json::from_str(&line).ok();
            }
            if let Some(mut stopped) = held.take() {
                let _ = stopped.child.kill();
                let _ = stopped.child.wait();
            }
        }
        None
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

    /// Run `id`, when the caller of `headers` is the person who started it
    /// and may `check` it (read or cancel) by a request of `method` to
    /// `path`. Anyone else is told there is no such run, and a caller the
    /// action's policy refuses is told so, as `corvid serve` tells them.
    async fn reachable(state: &AppState, id: &str, headers: &HeaderMap, (method, path, check): (&str, &str, &'static str), request_id: &str, started: Instant) -> Result<Arc<Run>, Response> {
        let run = runs().lock().unwrap().get(id).cloned();
        if let Some(run) = run {
            match reader_is_starter(&run, headers, check).await {
                Checked::Starter => return Ok(run),
                Checked::Other => {}
                Checked::Refused(status, body) => return Err(complete(state.clone(), method, path, status, "application/json", body, request_id.to_string(), started)),
            }
        }
        let body = serde_json::json!({ "error": UNKNOWN_RUN, "detail": UNKNOWN_RUN_DETAIL }).to_string();
        let mut response = complete(state.clone(), method, path, 404, "application/json", body, request_id.to_string(), started);
        private(response.headers_mut());
        Err(response)
    }

    /// A snapshot as a status read and the progress stream give it: the
    /// run, its state and its groups.
    fn snapshot(run: &str, held: &serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
        let mut body = serde_json::Map::new();
        body.insert("run".into(), serde_json::Value::String(run.to_string()));
        body.insert("state".into(), held["state"].clone());
        body.insert("groups".into(), held["groups"].clone());
        body
    }

    /// `GET /runs/<run>/progress`: the run's snapshots as Server-Sent
    /// Events, the current one first and the final one last, to the person
    /// who started it. They are checked again before every delivery and
    /// once a second while nothing changes, so a revoked session or role
    /// ends the stream.
    pub async fn progress(State(state): State<AppState>, Path(id): Path<String>, headers: HeaderMap) -> Response {
        use axum::response::sse::{Event, Sse};
        use axum::response::IntoResponse;
        let started = Instant::now();
        let request_id = super::request_id();
        let path = format!("/runs/{id}/progress");
        let run = match reachable(&state, &id, &headers, ("GET", &path, "read"), &request_id, started).await {
            Ok(run) => run,
            Err(refused) => return refused,
        };
        // Subscribing takes the current snapshot with it, so nothing falls
        // between reading the run and following it.
        let mut updates = run.progress.subscribe();
        let (events, delivered) = tokio::sync::mpsc::channel::<Result<Event, std::convert::Infallible>>(16);
        tokio::spawn(async move {
            let mut sent: Option<u64> = None;
            loop {
                if !matches!(reader_is_starter(&run, &headers, "read").await, Checked::Starter) {
                    return;
                }
                let held = updates.borrow_and_update().clone();
                let held_id = held["id"].as_u64().unwrap_or(0);
                if sent.map_or(true, |sent| held_id > sent) {
                    sent = Some(held_id);
                    let data = serde_json::Value::Object(snapshot(&id, &held)).to_string();
                    let event = Event::default().id(held_id.to_string()).event(PROGRESS_EVENT).data(data);
                    if events.send(Ok(event)).await.is_err() || held["state"] != RUNNING {
                        return;
                    }
                    continue;
                }
                tokio::select! {
                    changed = updates.changed() => {
                        if changed.is_err() {
                            return;
                        }
                    }
                    _ = tokio::time::sleep(std::time::Duration::from_millis(ACCESS_RECHECK_MS)) => {}
                    _ = events.closed() => return,
                }
            }
        });
        super::REQUEST_TOTAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        super::trace_response(&request_id, "GET", &path, 200, started);
        super::maybe_shutdown(&state);
        let mut response = Sse::new(tokio_stream::wrappers::ReceiverStream::new(delivered)).into_response();
        let headers = response.headers_mut();
        if let Ok(value) = HeaderValue::from_str(&request_id) {
            headers.insert(super::answer_headers::REQUEST_ID, value);
        }
        private(headers);
        response
    }

    /// `POST /runs/<run>/cancel`: stop a run, allowed to exactly who may
    /// read it, a session's request carrying its CSRF token. A run still
    /// going answers `202` with its status while it stops at its next call;
    /// one that already ended answers `200` with its final status,
    /// unchanged, as `corvid serve` answers. Nothing that ran is undone.
    pub async fn cancel(State(state): State<AppState>, Path(id): Path<String>, headers: HeaderMap) -> Response {
        let started = Instant::now();
        let request_id = super::request_id();
        let path = format!("/runs/{id}/cancel");
        let run = match reachable(&state, &id, &headers, ("POST", &path, "cancel"), &request_id, started).await {
            Ok(run) => run,
            Err(refused) => return refused,
        };
        let ended = run.ended.lock().unwrap().is_some();
        if !ended {
            // A runner that reads its whole input as the call's body has no
            // way to hear the cancel: refused by name, never answered as
            // cancelled when it was not.
            if !run.canceller.listens() {
                return not_built(state, "POST", path, "a built server cancels a run whose call's body it sent whole; this call's body was streamed, and its run is cancelled under `corvid serve` only for now");
            }
            run.canceller.cancel();
        }
        let status = if ended { 200 } else { 202 };
        let mut response = complete(state, "POST", &path, status, "application/json", status_body(&id, &run), request_id, started);
        private(response.headers_mut());
        response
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
