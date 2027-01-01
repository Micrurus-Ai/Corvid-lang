//! A request past its declared time limit is ended
//! (docs/proposals/a-request-time-limit-is-declared.md). A server declares
//! `timeout: 2s`; a request that runs longer is answered `504` with one
//! body, its program is stopped between two steps, and its run is recorded
//! as failed with the same sentence. Nothing in the program sees the stop:
//! no `try ... timeout` takes it, and an open `atomic` rolls back.
//!
//! One program and one set of expected answers, held to each server in
//! [`servers`]: every test takes the server as a value, so a server that
//! enforces the limit is added there and nowhere else.
//!
//! A slow step is a prompt whose test answer waits
//! (`CORVID_TEST_MOCK_LLM_LATENCY_MS`): `never` waits ten minutes, `soon`
//! three seconds, longer than the limit, `item` a second and a half,
//! inside it, and `outlasting` a little over a minute, longer than the
//! least time an answer may be kept for retries.

mod serve_support;

use corvid_trace_schema::{read_events_from_path, TraceEvent};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const LATE: &str = "this request did not finish within its 2-second limit";

const PROGRAM: &str = r#"database desk:
    engine: sqlite
    location: "desk.sqlite"

table Note:
    key id: Int numbered
    text: String

identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        helper: "notes.write"
        manager: "approvals.decide"

prompt never(question: String) -> String:
    "Answer {question}."

prompt soon(question: String) -> String:
    "Answer {question}."

prompt item(question: String) -> String:
    "Answer {question}."

prompt outlasting(question: String) -> String:
    "Answer {question}."

type Ask:
    id: Int

agent turn_for_ever() -> Int:
    turns = 0
    while turns >= 0:
        turns = turns + 1
    return turns

agent stalled() -> Stream<Int>:
    yield 1
    said = never("the second item")
    yield 2

agent steady() -> Stream<Int>:
    first = item("one")
    yield 1
    second = item("two")
    yield 2
    third = item("three")
    yield 3

agent long_answer() -> Stream<String>:
    for line in range(0, 60000):
        yield "a line of a long answer, long enough that a caller who does not read leaves the server with nowhere to put the next one, whatever room the connection has for what was sent and not yet read, and so on"

agent turning_after_one() -> Stream<Int>:
    yield 1
    turns = turn_for_ever()
    yield turns

action summarize(card: Int) -> String requires authenticated:
    assistants: allow "Summarize a card."
    return never(card.to_string())

action patient(card: Int) -> String requires authenticated:
    timeout: 60s
    return soon(card.to_string())

action outlast(card: Int) -> String requires authenticated:
    timeout: 120s
    return outlasting(card.to_string())

action follow(card: Int) -> String requires authenticated:
    return soon(card.to_string())

action watch(card: Int) -> Stream<Int> requires authenticated:
    return stalled()

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server desk_api:
    timeout: 2s
    retries answered for: 1 hours

    route GET "/slow" -> json String:
        noted = Note.add("asked")
        return never("why")

    route GET "/turning" -> json Int:
        return turn_for_ever()

    route GET "/together" -> json String:
        atomic:
            first = Note.add("first")
            turns = turn_for_ever()
        return "both"

    route GET "/caught" -> json String:
        said = try never("why") timeout 60000 on error retry 2 times backoff linear 0 else "caught"
        noted = Note.add("after " + said)
        return said

    route GET "/patient" -> json String:
        timeout: 60s
        return soon("why")

    route GET "/unlimited" -> json String:
        timeout: none
        return soon("why")

    route GET "/stalled" -> json Stream<Int>:
        return stalled()

    route GET "/steady" -> json Stream<Int>:
        return steady()

    route GET "/long-answer" -> json Stream<String>:
        return long_answer()

    route GET "/turning-after-one" -> json Stream<Int>:
        return turning_after_one()

    @approval(role: "manager", risk: "payout", data: "account", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/held" body Ask -> json String requires authenticated:
        approve SendMoney(body.id)
        paid = Note.add("paid " + body.id.to_string())
        return "paid " + body.id.to_string()

    @approval(role: "manager", risk: "payout", data: "account", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/held-then-slow" body Ask -> json String requires authenticated:
        approve SendMoney(body.id)
        return never("why")

    route GET "/notes" -> json List<String>:
        return Note.all().map(note -> note.text)
"#;

/// A server that declares no limit keeps what `corvid serve` always did.
const UNDECLARED: &str = r#"prompt soon(question: String) -> String:
    "Answer {question}."

traces: none

server desk_api:
    route GET "/soon" -> json String:
        return soon("why")
"#;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Server {
    Serve,
    /// `corvid build --target=server`, whose runner stops itself at the
    /// limit.
    Built,
}

/// The servers every test runs on.
fn servers() -> Vec<Server> {
    vec![Server::Serve, Server::Built]
}

/// A running server, stopped when dropped, and what it keeps.
struct Desk {
    child: Child,
    port: u16,
    dir: tempfile::TempDir,
    helper: Vec<(String, String)>,
    manager: Vec<(String, String)>,
    /// What the server wrote to its log, also echoed to the test's.
    log: std::sync::Arc<std::sync::Mutex<String>>,
}

impl Drop for Desk {
    /// Stops the server, and holds, for every test, that no runner of it
    /// aborted (`no_runner_aborted`).
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.no_runner_aborted();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn corvid(dir: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "corvid {args:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

impl Desk {
    /// The program with its database made, a helper who asks and a manager
    /// who decides, on `server`.
    fn open(server: Server) -> Self {
        Self::open_with(server, PROGRAM)
    }

    /// [`Self::open`], with `program` in place of the program.
    fn open_with(server: Server, program: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), program).unwrap();
        corvid(dir.path(), &["migrate", "plan", "main.cor"]);
        corvid(dir.path(), &["migrate", "up", "--database", "desk.sqlite"]);
        Self::start(server, dir)
    }

    fn start(server: Server, dir: tempfile::TempDir) -> Self {
        let data = dir.path().join("state");
        std::fs::create_dir_all(&data).unwrap();
        let helper = serve_support::seed_actor(&data, "hana", "helper");
        let manager = serve_support::seed_actor(&data, "mo", "manager");
        Self::start_signed_in(server, dir, helper, manager)
    }

    /// [`Self::start`], with its helper and manager already signed in.
    fn start_signed_in(server: Server, dir: tempfile::TempDir, helper: Vec<(String, String)>, manager: Vec<(String, String)>) -> Self {
        let data = dir.path().join("state");
        let mut command = match server {
            Server::Serve => {
                let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
                command.args(["serve", "--for-tests", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
                command
            }
            Server::Built => serve_support::built_server(dir.path()),
        };
        // Each call takes the next wait of its prompt's list.
        let every_call = |milliseconds: u64| vec![milliseconds; 20];
        let waits = json!({ "never": every_call(600_000), "soon": every_call(3_000), "item": every_call(1_500), "outlasting": every_call(62_000) });
        command
            .env("CORVID_SERVE_DATA_DIR", &data)
            .env("CORVID_TEST_TRACE_DIR", dir.path().join("traces"))
            .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .env("CORVID_MODEL", "test-model")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_RESPONSE", "answered")
            .env("CORVID_TEST_MOCK_LLM_LATENCY_MS", waits.to_string())
            // A keyed call that still runs says so five times a second, so
            // a test sees it without waiting a minute.
            .env("CORVID_TEST_STILL_RUNNING_EVERY_MS", "200")
            .stderr(std::process::Stdio::piped());
        let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
        let log = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        if let Some(stderr) = child.stderr.take() {
            let kept = log.clone();
            std::thread::spawn(move || {
                use std::io::BufRead;
                for line in std::io::BufReader::new(stderr).lines().map_while(Result::ok) {
                    eprintln!("{line}");
                    let mut text = kept.lock().unwrap();
                    text.push_str(&line);
                    text.push('\n');
                }
            });
        }
        Desk { child, port, dir, helper, manager, log }
    }

    /// This server killed, as a crash ends it, and `server` started again on
    /// what it kept.
    fn killed_and_started_again(mut self, server: Server) -> Self {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let dir = std::mem::replace(&mut self.dir, tempfile::tempdir().unwrap());
        let (helper, manager) = (self.helper.clone(), self.manager.clone());
        drop(self);
        Self::start_signed_in(server, dir, helper, manager)
    }

    /// No runner of this server ended by aborting: a runner stopped at its
    /// limit while its program's thread waited once aborted as it ended,
    /// and its request was answered with the general failure.
    fn no_runner_aborted(&self) {
        // The last lines may still be on their way.
        std::thread::sleep(Duration::from_millis(200));
        let log = self.log.lock().unwrap();
        assert!(!log.contains("fatal runtime error") && !log.contains("SIGABRT"), "a runner aborted:\n{log}");
    }

    fn send(&self, method: &str, path: &str, body: &str, headers: &[(String, String)]) -> Answered {
        self.send_as(method, path, "application/json", body, headers)
    }

    fn send_as(&self, method: &str, path: &str, content_type: &str, body: &str, headers: &[(String, String)]) -> Answered {
        let asked = Instant::now();
        let (status, headers, body) =
            serve_support::request_as(self.port, method, path, content_type, body, headers).unwrap_or_else(|| panic!("{method} {path} was not answered"));
        Answered { status, headers, body, took: asked.elapsed() }
    }

    fn get(&self, path: &str) -> Answered {
        self.send("GET", path, "", &[])
    }

    fn notes(&self) -> Value {
        self.get("/notes").body
    }

    /// The events of the run `answered` names, once the run has ended.
    fn run_of(&self, answered: &Answered) -> Vec<TraceEvent> {
        let run = answered.header("corvid-run").expect("the answer names its run");
        let traces = self.dir.path().join("traces");
        for _ in 0..50 {
            let files: Vec<PathBuf> = std::fs::read_dir(&traces).unwrap().flatten().map(|entry| entry.path()).collect();
            for file in files {
                let Ok(events) = read_events_from_path(&file) else { continue };
                if events.iter().any(|event| matches!(event, TraceEvent::RunCompleted { run_id, .. } if run_id == run)) {
                    return events;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("the run `{run}` never ended");
    }

    /// The person's newest call, as their activity shows it.
    fn newest_call(&self) -> Value {
        let history = self.send("GET", "/__activity", "", &self.helper).body;
        history["activity"][0].clone()
    }

    /// The processor time the server has used, in clock ticks: a program
    /// that goes on after its answer keeps using it.
    #[cfg(target_os = "linux")]
    fn processor_ticks(&self) -> u64 {
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", self.child.id())).unwrap();
        let after_name = stat.rsplit(')').next().unwrap();
        let fields: Vec<&str> = after_name.split_whitespace().collect();
        fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap()
    }
}

#[derive(Debug, Clone)]
struct Answered {
    status: u16,
    headers: Vec<(String, String)>,
    body: Value,
    took: Duration,
}

impl Answered {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(header, _)| header == name).map(|(_, value)| value.as_str())
    }

    /// The events of a streamed answer, without the chunk sizes.
    fn events(&self) -> Vec<String> {
        let raw = self.body.as_str().unwrap_or_else(|| panic!("a stream was answered {self:?}"));
        raw.lines().filter(|line| line.starts_with("event: ") || line.starts_with("data: ")).map(str::to_string).collect()
    }

    /// Answered `504` with the one body, at the limit and not later.
    #[track_caller]
    fn is_late(&self, what: &str) {
        assert_eq!((self.status, &self.body), (504, &json!({ "error": "request_timeout", "detail": LATE })), "{what}: {self:?}");
        assert!(self.took >= Duration::from_millis(1_900) && self.took < Duration::from_secs(4), "{what} was answered after {:?}", self.took);
    }
}

/// How the run in `events` ended: whether it succeeded, and its error. A
/// run ends once, and nothing in it is recorded afterwards: it completed or
/// it was late, never both.
fn end_of(events: &[TraceEvent]) -> (bool, Option<String>) {
    let ends = events.iter().filter(|event| matches!(event, TraceEvent::RunCompleted { .. })).count();
    assert_eq!(ends, 1, "a run ends once: {events:?}");
    match events.last() {
        Some(TraceEvent::RunCompleted { ok, error, .. }) => (*ok, error.clone()),
        other => panic!("the run's last event is {other:?}"),
    }
}

fn failed() -> Value {
    json!({ "error": "request_timeout", "detail": LATE })
}

#[test]
fn a_request_that_outlasts_its_limit_is_answered_504_and_its_run_says_so() {
    for server in servers() {
        let desk = Desk::open(server);
        let late = desk.get("/slow");
        late.is_late(&format!("{server:?}: a model call that outlasts the limit"));
        let run = desk.run_of(&late);
        assert_eq!(end_of(&run), (false, Some(LATE.to_string())), "{server:?}: the run failed with the sentence");
        let finished = run.iter().filter_map(|event| match event {
            TraceEvent::ToolResult { tool, .. } => Some(tool.as_str()),
            _ => None,
        });
        assert!(finished.last().is_some_and(|step| step.contains("Note")), "{server:?}: the last step that finished is in the run: {run:?}");
        assert!(!run.iter().any(|event| matches!(event, TraceEvent::LlmResult { .. })), "{server:?}: the call the stop ended has no result");
        assert_eq!(desk.notes(), json!(["asked"]), "{server:?}: a write made before the stop stays");
    }
}

#[test]
fn a_route_s_own_limit_replaces_the_server_s_and_none_is_no_limit() {
    for server in servers() {
        let desk = Desk::open(server);
        for path in ["/patient", "/unlimited"] {
            let answered = desk.get(path);
            assert_eq!((answered.status, &answered.body), (200, &json!("answered")), "{server:?} {path}: {answered:?}");
            assert!(answered.took >= Duration::from_secs(3), "{server:?} {path} ran past the server's limit");
        }
        let answered = desk.send("POST", "/actions/patient", r#"{"card":1}"#, &desk.helper);
        assert_eq!((answered.status, &answered.body), (200, &json!("answered")), "{server:?}: an action's own limit: {answered:?}");
    }
}

#[test]
fn a_server_that_declares_no_limit_ends_nothing_at_two_seconds() {
    for server in servers() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), UNDECLARED).unwrap();
        let desk = Desk::start(server, dir);
        let answered = desk.get("/soon");
        assert_eq!((answered.status, &answered.body), (200, &json!("answered")), "{server:?}: {answered:?}");
    }
}

/// A calculation that calls nothing never waits for anything, so ending it
/// takes more than no longer listening to it: once its caller is answered,
/// the server uses no processor time, and still answers.
#[test]
fn a_loop_that_calls_nothing_is_ended_and_stops_using_the_processor() {
    for server in servers() {
        let desk = Desk::open(server);
        let late = std::thread::scope(|scope| {
            let calls: Vec<_> = (0..4).map(|_| scope.spawn(|| desk.get("/turning"))).collect();
            calls.into_iter().map(|call| call.join().unwrap()).collect::<Vec<_>>()
        });
        for answered in &late {
            answered.is_late(&format!("{server:?}: a loop that never ends"));
            assert_eq!(end_of(&desk.run_of(answered)), (false, Some(LATE.to_string())), "{server:?}");
        }
        #[cfg(target_os = "linux")]
        {
            let before = desk.processor_ticks();
            std::thread::sleep(Duration::from_secs(2));
            let used = desk.processor_ticks() - before;
            // Two seconds of one processor is 200 ticks.
            assert!(used < 50, "{server:?}: a loop goes on after its answer: {used} ticks in two seconds");
        }
        assert_eq!(desk.notes(), json!([]), "{server:?} still answers");
    }
}

#[test]
fn an_atomic_block_open_at_the_limit_rolls_back() {
    for server in servers() {
        let desk = Desk::open(server);
        desk.get("/together").is_late(&format!("{server:?}: an open block"));
        assert_eq!(desk.notes(), json!([]), "{server:?}: the block's write is not made");
        // The database takes writes again: the block no longer holds it.
        desk.get("/slow").is_late("a write after a rolled back block");
        assert_eq!(desk.notes(), json!(["asked"]), "{server:?}");
    }
}

#[test]
fn a_try_around_the_call_does_not_take_the_stop() {
    for server in servers() {
        let desk = Desk::open(server);
        desk.get("/caught").is_late(&format!("{server:?}: `try ... timeout ... else`"));
        assert_eq!(desk.notes(), json!([]), "{server:?}: nothing after the `try` ran");
    }
}

#[test]
fn a_stream_is_held_to_the_limit_for_each_item() {
    for server in servers() {
        let desk = Desk::open(server);
        let one_then_late = vec!["event: chunk".to_string(), "data: 1".into(), "event: failed".into(), format!("data: {}", failed())];
        for path in ["/stalled", "/turning-after-one"] {
            let stalled = desk.get(path);
            assert_eq!((stalled.status, stalled.events()), (200, one_then_late.clone()), "{server:?} {path}");
            assert!(stalled.took < Duration::from_secs(5), "{server:?} {path} ended after {:?}", stalled.took);
            assert_eq!(end_of(&desk.run_of(&stalled)), (false, Some(LATE.to_string())), "{server:?} {path}: the run failed");
        }
        // Three waits of a second and a half, each inside the limit.
        let steady = desk.get("/steady");
        assert_eq!(steady.events().last().map(String::as_str), Some("data: null"), "{server:?}: {steady:?}");
        assert!(steady.took > Duration::from_secs(4), "{server:?}: the stream ran past the limit in all");

        let watched = desk.send("POST", "/actions/watch", r#"{"card":1}"#, &desk.helper);
        assert_eq!((watched.status, watched.events()), (200, one_then_late), "{server:?}: an action's stream");
        let call = desk.newest_call();
        assert_eq!((&call["execution"]["status"], &call["execution"]["error"]["public"]), (&json!("failed"), &json!(LATE)), "{server:?}: {call}");
    }
}

/// Once an item is sent, nobody waits for the next until the caller is
/// ready for it: a caller who stops reading for longer than the limit still
/// gets the whole answer.
#[test]
fn a_caller_slow_to_read_does_not_make_the_request_late() {
    use std::io::{Read, Write};
    for server in servers() {
        let desk = Desk::open(server);
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", desk.port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        write!(stream, "GET /long-answer HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
        std::thread::sleep(Duration::from_secs(4));
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).unwrap();
        let head = raw.windows(4).position(|four| four == b"\r\n\r\n").expect("an answer") + 4;
        assert!(String::from_utf8_lossy(&raw[..head]).to_ascii_lowercase().contains("transfer-encoding: chunked"), "{server:?}");
        let answer = String::from_utf8(serve_support::unchunked(&raw[head..])).unwrap();
        let last = &answer[answer.len().saturating_sub(400)..];
        assert_eq!(answer.matches("event: chunk\n").count(), 60_000, "{server:?} ended the answer with: {last}");
        assert!(answer.contains("event: completed") && !answer.contains("event: failed"), "{server:?}: {last}");
    }
}

#[test]
fn time_spent_waiting_for_a_person_does_not_count() {
    let mut late_approvals = Vec::new();
    for server in servers() {
        let desk = Desk::open(server);
        let ask = |path: &str| {
            let held = desk.send("POST", path, r#"{"id":1}"#, &desk.helper);
            assert_eq!(held.status, 202, "{server:?} {path}: {held:?}");
            held.body["approval_id"].as_str().unwrap().to_string()
        };
        let (paid, slow) = (ask("/held"), ask("/held-then-slow"));
        std::thread::sleep(Duration::from_secs(3));
        let approve = |id: &str| desk.send("POST", &format!("/__approvals/{id}/approve"), "", &desk.manager);
        let approved = approve(&paid);
        assert_eq!((approved.status, &approved.body["result"]), (200, &json!("paid 1")), "{server:?}: {approved:?}");
        assert_eq!(desk.notes(), json!(["paid 1"]), "{server:?}");
        // The run it resumes in has the whole limit again, and no more.
        let ended = approve(&slow);
        assert!(ended.took >= Duration::from_millis(1_900) && ended.took < Duration::from_secs(4), "{server:?}: {ended:?}");
        assert!(ended.body.to_string().contains(LATE), "{server:?}: {ended:?}");
        // Its retry names the approval, which is each server's own.
        let mut body = ended.body.clone();
        if let Some(url) = body.pointer_mut("/retry/url") {
            *url = json!(url.as_str().unwrap_or_default().replace(slow.as_str(), "<id>"));
        }
        late_approvals.push((server, ended.status, body));
    }
    // The approval of a run past its limit is answered alike by both
    // servers, `corvid serve`'s answer first, status and body: a runner
    // that aborted as it stopped was answered with the general failure.
    let (reference, status, body) = &late_approvals[0];
    for (server, other_status, other_body) in &late_approvals[1..] {
        assert_eq!((other_status, other_body), (status, body), "{server:?} answers the late approval as {reference:?} does");
    }
}

/// An approved request runs again in a run its approval's runner starts.
/// A built server holds that runner only to the widest limit any route
/// declares, which here is none (`/unlimited`), so the approval's runner
/// holds the run to its own route's limit and a second more. The run is
/// frozen on the built server, so it cannot stop itself at its limit, as a
/// run whose end hangs would not, and the approval is still answered at the
/// route's limit and a second, as `corvid serve` answers it at the limit,
/// and the frozen run is gone.
#[cfg(unix)]
#[test]
fn an_approved_run_that_does_not_stop_itself_is_stopped_at_its_route_s_limit() {
    let mut late_approvals = Vec::new();
    for server in servers() {
        let desk = Desk::open(server);
        let held = desk.send("POST", "/held-then-slow", r#"{"id":1}"#, &desk.helper);
        assert_eq!(held.status, 202, "{server:?}: {held:?}");
        let id = held.body["approval_id"].as_str().unwrap().to_string();
        let frozen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u32>::new()));
        let deciding = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let freezer = (server == Server::Built).then(|| {
            let (frozen, deciding, server_pid) = (frozen.clone(), deciding.clone(), desk.child.id());
            std::thread::spawn(move || freeze_held_runs(server_pid, &deciding, &frozen))
        });
        let ended = desk.send("POST", &format!("/__approvals/{id}/approve"), "", &desk.manager);
        deciding.store(false, std::sync::atomic::Ordering::Release);
        if let Some(freezer) = freezer {
            freezer.join().unwrap();
            let frozen = frozen.lock().unwrap().clone();
            assert!(!frozen.is_empty(), "the approved run was never seen to freeze it");
            for pid in frozen {
                assert!(!alive(pid), "the frozen run {pid} was left running");
            }
        }
        assert!(ended.took >= Duration::from_millis(1_900) && ended.took < Duration::from_secs(5), "{server:?}: {ended:?}");
        assert!(ended.body.to_string().contains(LATE), "{server:?}: {ended:?}");
        let mut body = ended.body.clone();
        if let Some(url) = body.pointer_mut("/retry/url") {
            *url = json!(url.as_str().unwrap_or_default().replace(id.as_str(), "<id>"));
        }
        late_approvals.push((server, ended.status, body));
    }
    let (reference, status, body) = &late_approvals[0];
    for (server, other_status, other_body) in &late_approvals[1..] {
        assert_eq!((other_status, other_body), (status, body), "{server:?} answers the stopped approved run as {reference:?} answers the late one");
    }
}

#[cfg(unix)]
/// While `deciding`, freeze each run the server's runners start that has
/// lived half a second: an approved run, which waits on its slow prompt,
/// and never the quick check of the held request that comes before it.
fn freeze_held_runs(server: u32, deciding: &std::sync::atomic::AtomicBool, frozen: &std::sync::Mutex<Vec<u32>>) {
    let mut first_seen = std::collections::HashMap::<u32, Instant>::new();
    while deciding.load(std::sync::atomic::Ordering::Acquire) {
        for runner in children_of(server) {
            for run in children_of(runner) {
                let seen = *first_seen.entry(run).or_insert_with(Instant::now);
                if seen.elapsed() >= Duration::from_millis(500) && !frozen.lock().unwrap().contains(&run) {
                    assert!(Command::new("kill").args(["-STOP", &run.to_string()]).status().unwrap().success());
                    frozen.lock().unwrap().push(run);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What `read` gives as soon as it gives something. A busy machine can take
/// seconds to start a built server's runner, so a test waits for what it
/// needs and never for a time that is usually enough.
fn soon<T>(read: impl Fn() -> Option<T>) -> Option<T> {
    let started = Instant::now();
    loop {
        let found = read();
        if found.is_some() || started.elapsed() > Duration::from_secs(60) {
            return found;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whether the store of kept answers holds `key`, which a call keeps before
/// it does anything else.
fn key_is_held(store: &std::path::Path, key: &str) -> bool {
    rusqlite::Connection::open(store)
        .ok()
        .and_then(|store| store.query_row("select seen_ms from answered_calls where key = ?1", [key], |row| row.get::<_, Option<i64>>(0)).ok().flatten())
        .is_some()
}

#[cfg(unix)]
/// While `calling`, freeze the process the server starts after `before`,
/// with the processes it starts, once `started` says the call has begun:
/// the runner of a slow call, which then cannot stop itself at its limit.
/// A runner frozen before it kept the call's key has run nothing under it,
/// and a retry is then right to run. A time to live was no sign of that: on
/// a busy machine half a second was too short.
fn freeze_new_runners(server: u32, before: &[u32], started: impl Fn() -> bool, calling: &std::sync::atomic::AtomicBool, frozen: &std::sync::Mutex<Vec<u32>>) {
    while calling.load(std::sync::atomic::Ordering::Acquire) && !started() {
        std::thread::sleep(Duration::from_millis(20));
    }
    while calling.load(std::sync::atomic::Ordering::Acquire) {
        for runner in children_of(server).into_iter().filter(|pid| !before.contains(pid)) {
            if !frozen.lock().unwrap().contains(&runner) {
                let family: Vec<u32> = std::iter::once(runner).chain(children_of(runner)).collect();
                for pid in family {
                    let _ = Command::new("kill").args(["-STOP", &pid.to_string()]).status();
                    frozen.lock().unwrap().push(pid);
                }
            }
        }
        // Only the call's own runner. The server starts short runs of its own
        // once it has stopped that one, to end the activity entry and to keep
        // the answer, and it waits for them: on a busy machine one was alive
        // long enough to be frozen too, and the call was never answered.
        if !frozen.lock().unwrap().is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(unix)]
fn children_of(pid: u32) -> Vec<u32> {
    let out = Command::new("pgrep").args(["-P", &pid.to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|line| line.trim().parse().ok()).collect()
}

#[cfg(unix)]
/// Whether process `pid` still exists, ended and not yet reaped included.
fn alive(pid: u32) -> bool {
    let out = Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    !stat.trim().is_empty()
}

#[test]
fn an_action_past_its_limit_is_told_to_every_caller_and_recorded_as_failed() {
    for server in servers() {
        let desk = Desk::open(server);
        let recorded = |what: &str| {
            let call = desk.newest_call();
            assert_eq!((&call["action"], &call["execution"]["status"], &call["execution"]["error"]["public"]), (&json!("summarize"), &json!("failed"), &json!(LATE)), "{server:?} {what}: {call}");
        };

        // JSON, with a key: the retry gets the kept answer, and nothing
        // runs again, as for any other failed call.
        let keyed = serve_support::with(&desk.helper, ("Idempotency-Key", "summarize-1"));
        let answered = desk.send("POST", "/actions/summarize", r#"{"card":1}"#, &keyed);
        answered.is_late(&format!("{server:?}: an action"));
        assert_eq!(end_of(&desk.run_of(&answered)), (false, Some(LATE.to_string())), "{server:?}");
        recorded("JSON");
        let again = desk.send("POST", "/actions/summarize", r#"{"card":1}"#, &keyed);
        assert_eq!((again.status, &again.body, again.header("idempotent-replayed")), (504, &failed(), Some("true")), "{server:?}: {again:?}");

        // A person's browser gets the sentence in a page.
        let browser = serve_support::with(&desk.helper, ("Accept", "text/html"));
        let page = desk.send_as("POST", "/actions/summarize", "application/x-www-form-urlencoded", "card=2", &browser);
        let shown = page.body.as_str().unwrap_or_else(|| panic!("{server:?}: a browser was answered {page:?}"));
        assert!(page.status == 504 && shown.contains("<!doctype html>") && shown.contains(LATE), "{server:?}: {page:?}");
        recorded("a form");

        // An assistant reads a tool error with the same words and code.
        let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "summarize", "arguments": { "card": 3 } } });
        let told = desk.send("POST", "/mcp", &call.to_string(), &desk.helper);
        let result = &told.body["result"];
        assert_eq!((told.status, &result["isError"], &result["content"][0]["text"], &result["structuredContent"]), (200, &json!(true), &json!(LATE), &failed()), "{server:?}: {told:?}");
        recorded("an assistant");
    }
}

/// A keyed call that still runs says so to the store while it runs, on
/// both servers, so a retry is told it still runs however long it takes.
/// Once its caller has left, it says so no more, and the server that
/// stopped it keeps the answer for a call that stopped part way at once,
/// so its retry is told so and nothing runs again under the key. Read from
/// the store, where only that saying writes `seen_ms`, and where nothing
/// but the server writes an answer before a retry arrives.
#[test]
fn a_keyed_call_says_it_still_runs_until_it_ends_or_its_caller_leaves() {
    use std::io::Write;
    let mut names_a_run = Vec::new();
    for server in servers() {
        let desk = Desk::open(server);
        let store = desk.dir.path().join("state").join("answered_calls.sqlite");
        let seen = |key: &str| -> Option<i64> {
            let store = rusqlite::Connection::open(&store).ok()?;
            store.query_row("select seen_ms from answered_calls where key = ?1", [key], |row| row.get(0)).ok().flatten()
        };

        // `patient` takes three seconds, within its own limit of sixty.
        std::thread::scope(|scope| {
            let (desk, keyed) = (&desk, serve_support::with(&desk.helper, ("Idempotency-Key", "long-1")));
            let call = scope.spawn(move || desk.send("POST", "/actions/patient", r#"{"card":1}"#, &keyed));
            let first = soon(|| seen("long-1"));
            let second = soon(|| seen("long-1").filter(|at| Some(*at) > first));
            assert!(first.is_some() && second.is_some(), "{server:?}: a call that still runs says so: {first:?} then {second:?}");
            assert_eq!(call.join().unwrap().status, 200, "{server:?}");
        });

        // A caller that leaves part way: its call stops saying it runs.
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", desk.port)).unwrap();
        let body = r#"{"card":2}"#;
        let mut head = format!("POST /actions/patient HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nIdempotency-Key: left-1\r\n", body.len());
        for (name, value) in &desk.helper {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        write!(stream, "{head}\r\n{body}").unwrap();
        assert!(soon(|| seen("left-1")).is_some(), "{server:?}: the call said it runs before its caller left");
        drop(stream);
        let kept = || -> Option<i64> { rusqlite::Connection::open(&store).ok()?.query_row("select status from answered_calls where key = 'left-1'", [], |row| row.get(0)).ok().flatten() };
        assert!(soon(kept).is_some(), "{server:?}: the server never kept an answer for the call it stopped");
        let after = seen("left-1");
        std::thread::sleep(Duration::from_millis(1_000));
        assert_eq!(seen("left-1"), after, "{server:?}: a call whose caller left says no more that it runs");
        let kept: Option<i64> = rusqlite::Connection::open(&store).unwrap().query_row("select status from answered_calls where key = 'left-1'", [], |row| row.get(0)).unwrap();
        assert_eq!(kept, Some(409), "{server:?}: the server that stopped the call kept its answer before any retry came");

        // Its retry is told the first call stopped part way, and nothing runs.
        let retry = desk.send("POST", "/actions/patient", body, &serve_support::with(&desk.helper, ("Idempotency-Key", "left-1")));
        assert_eq!((retry.status, &retry.body["error"], retry.header("idempotent-replayed")), (409, &json!("call_stopped_part_way"), Some("true")), "{server:?}: {retry:?}");
        assert_eq!(
            retry.body["detail"],
            "the first call with this key stopped before it answered, and may have done part of its work; look at what it did before you send it again with a new key",
            "{server:?}"
        );
        names_a_run.push((server, retry.body.get("run").map(|run| run.is_string())));
    }
    let named: Vec<Option<bool>> = names_a_run.iter().map(|(_, named)| *named).collect();
    assert!(named.windows(2).all(|pair| pair[0] == pair[1]), "both servers name the first call's run alike: {names_a_run:?}");
}

/// A built server that stops a runner itself, because the runner did not
/// stop at its limit, keeps the late answer for the call's key as the runner
/// would have kept it. Before, nothing ended the key's claim, so a retry was
/// told the first call was still running when it was already stopped. The
/// runner is frozen so that it cannot stop itself, every time.
#[cfg(unix)]
#[test]
fn a_runner_the_built_server_stops_leaves_its_late_answer_for_a_retry() {
    let desk = Desk::open(Server::Built);
    let keyed = serve_support::with(&desk.helper, ("Idempotency-Key", "frozen-1"));
    let frozen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u32>::new()));
    let calling = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let freezer = {
        let (frozen, calling, server_pid) = (frozen.clone(), calling.clone(), desk.child.id());
        let before = children_of(server_pid);
        let store = desk.dir.path().join("state").join("answered_calls.sqlite");
        std::thread::spawn(move || freeze_new_runners(server_pid, &before, || key_is_held(&store, "frozen-1"), &calling, &frozen))
    };
    let answered = desk.send("POST", "/actions/summarize", r#"{"card":1}"#, &keyed);
    calling.store(false, std::sync::atomic::Ordering::Release);
    freezer.join().unwrap();
    let frozen = frozen.lock().unwrap().clone();
    assert!(!frozen.is_empty(), "the call's run was never seen to freeze it");
    for pid in frozen {
        assert!(!alive(pid), "the frozen run {pid} was left running");
    }
    answered.is_late("a frozen action");
    let again = desk.send("POST", "/actions/summarize", r#"{"card":1}"#, &keyed);
    assert_eq!((again.status, &again.body, again.header("idempotent-replayed")), (504, &failed(), Some("true")), "{again:?}");
}

/// A keyed call whose server is killed mid-call, as a crash ends it, is
/// told to its retry once the server runs again: while the call may still
/// be running the retry is told so, and once it has been silent for the
/// store's wait (three sayings) it is told the call stopped part way.
/// Nothing runs a second time under the key. Before, the key was held for
/// ten minutes and then given to a second run.
#[test]
fn a_keyed_call_whose_server_crashed_tells_its_retry_it_stopped_part_way() {
    use std::io::Write;
    for server in servers() {
        let desk = Desk::open(server);
        let store = desk.dir.path().join("state").join("answered_calls.sqlite");
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", desk.port)).unwrap();
        let body = r#"{"card":4}"#;
        let mut head = format!("POST /actions/patient HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nIdempotency-Key: crash-1\r\n", body.len());
        for (name, value) in &desk.helper {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        write!(stream, "{head}\r\n{body}").unwrap();
        let heard = Instant::now() + Duration::from_secs(10);
        while !key_is_held(&store, "crash-1") {
            assert!(Instant::now() < heard, "{server:?}: the call was never heard running");
            std::thread::sleep(Duration::from_millis(50));
        }

        let desk = desk.killed_and_started_again(server);
        drop(stream);
        let keyed = serve_support::with(&desk.helper, ("Idempotency-Key", "crash-1"));
        let deadline = Instant::now() + Duration::from_secs(20);
        let told = loop {
            let retry = desk.send("POST", "/actions/patient", body, &keyed);
            if retry.status == 409 && retry.body["error"] == "retry_in_progress" && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            break retry;
        };
        assert_eq!((told.status, &told.body["error"], told.header("idempotent-replayed")), (409, &json!("call_stopped_part_way"), Some("true")), "{server:?}: {told:?}");
        let again = desk.send("POST", "/actions/patient", body, &keyed);
        assert_eq!((again.status, &again.body), (409, &told.body), "{server:?}: the answer is kept for later retries");
    }
}

/// A call's own answer is kept for the declared time from when it
/// answered, not from when it arrived: a call that takes longer than the
/// declared time still answers a retry sent just after it, and nothing
/// runs again. (That the key is free once the declared time has passed
/// since the answer is held by the store's own test, which needs no
/// minute's wait.)
#[test]
fn an_answer_is_kept_for_the_declared_time_from_when_it_answered() {
    use std::io::{Read, Write};
    let program = PROGRAM.replace("retries answered for: 1 hours", "retries answered for: 1 minute");
    for server in servers() {
        let desk = Desk::open_with(server, &program);
        let store = desk.dir.path().join("state").join("answered_calls.sqlite");
        let kept = || -> Option<i64> {
            let store = rusqlite::Connection::open(&store).ok()?;
            store.query_row("select status from answered_calls where key = 'outlast-1'", [], |row| row.get(0)).ok().flatten()
        };
        // `outlast` takes a little over a minute, longer than the minute
        // declared. Its caller stays to the end, on a connection of its own,
        // as the test's client waits twenty seconds at most.
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", desk.port)).unwrap();
        let body = r#"{"card":1}"#;
        let mut head = format!("POST /actions/outlast HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nIdempotency-Key: outlast-1\r\n", body.len());
        for (name, value) in &desk.helper {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        write!(stream, "{head}\r\n{body}").unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(120))).unwrap();
        let mut first = String::new();
        let _ = stream.read_to_string(&mut first);
        assert!(first.starts_with("HTTP/1.1 200"), "{server:?}: the first call answered: {first}");
        assert_eq!(kept(), Some(200), "{server:?}: its answer is kept");
        let keyed = serve_support::with(&desk.helper, ("Idempotency-Key", "outlast-1"));
        let retry = desk.send("POST", "/actions/outlast", body, &keyed);
        assert_eq!(
            (retry.status, retry.header("idempotent-replayed")),
            (200, Some("true")),
            "{server:?}: a retry just after the answer gets it, and nothing runs again: {retry:?}"
        );
        assert!(retry.took < Duration::from_secs(10), "{server:?}: the retry was answered from what was kept, not run: {retry:?}");
    }
}

#[test]
fn a_browser_that_opens_a_slow_page_reads_the_sentence() {
    for server in servers() {
        let desk = Desk::open(server);
        let page = desk.send("GET", "/slow", "", &[("Accept".to_string(), "text/html".to_string())]);
        let shown = page.body.as_str().unwrap_or_else(|| panic!("{server:?}: a browser was answered {page:?}"));
        assert!(page.status == 504 && shown.contains("<!doctype html>") && shown.contains(LATE), "{server:?}: {page:?}");
    }
}

/// A call answered with a run receipt has been answered: the limit covers
/// reaching the `202`, not the run that goes on.
#[test]
fn a_run_with_a_receipt_goes_on_past_the_limit() {
    for server in servers() {
        let desk = Desk::open(server);
        let started = desk.send("POST", "/actions/follow", r#"{"card":1}"#, &serve_support::with(&desk.helper, ("Prefer", "respond-async")));
        assert_eq!(started.status, 202, "{server:?}: {started:?}");
        let run = format!("/runs/{}", started.body["run"].as_str().unwrap());
        let deadline = Instant::now() + Duration::from_secs(20);
        let ended = loop {
            let status = desk.send("GET", &run, "", &desk.helper).body;
            if status["state"] != "running" || Instant::now() > deadline {
                break status;
            }
            std::thread::sleep(Duration::from_millis(200));
        };
        assert_eq!(ended["state"], "succeeded", "{server:?}: {ended}");
    }
}

/// The built server relays its runner's output as it reads it, so a chunk
/// may end inside `event: chunk`. Counted in the raw answer, that item is
/// missed; the test above once failed so, one short of 60,000.
#[test]
fn an_event_split_between_two_chunks_is_read_whole() {
    let raw = b"9\r\nevent: ch\r\nd\r\nunk\ndata: 1\n\n\r\n0\r\n\r\n";
    assert_eq!(String::from_utf8_lossy(raw).matches("event: chunk").count(), 0);
    assert_eq!(serve_support::unchunked(raw), b"event: chunk\ndata: 1\n\n");
}
