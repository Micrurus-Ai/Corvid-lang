//! A retried action call answered once, on both servers
//! (docs/proposals/built-servers-answer-retries-once.md). A program that
//! declares `retries answered for:` keeps each call's answer by person,
//! action and `Idempotency-Key`; a retry gets the kept answer, marked
//! `Idempotent-Replayed: true`, and the action does not run again.
//!
//! The same program runs under `corvid serve` and as a built server, each
//! with its own data directory, and the same calls are answered alike:
//! the first call, its retry, the key reused for another input, another
//! person's call with the same key, a key on an action that needs no
//! sign-in, a key that is not one, and a key on an action that answers a
//! stream, which is refused and kept nowhere. The built server serves each call
//! in a process of its own, so several retries sent at once run the action
//! once there too, and a restart keeps what was answered. Nothing kept
//! holds the caller's session.

mod serve_support;

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Child, Command};

const PROGRAM: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

action move_card(card: Int, to: String) -> String requires permission("board.edit"):
    return "moved " + card.to_string() + " to " + to

action ping() -> String requires anyone:
    return "pong"

action count(from: Int) -> Stream<Int> requires authenticated:
    yield from
    yield from + 1

traces: none

server app:
    retries answered for: 24 hours
"#;

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn settings<'a>(command: &'a mut Command, data: &Path) -> &'a mut Command {
    command
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
}

fn serve(dir: &Path, data: &Path) -> Running {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, data));
    Running(child, port)
}

fn built(dir: &Path, data: &Path) -> Running {
    let mut command = serve_support::built_server(dir);
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, data));
    Running(child, port)
}

/// A built server of the program, built once, started again from the same
/// binary.
fn built_again(dir: &Path, data: &Path) -> Running {
    let mut command = Command::new(dir.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" }));
    command.env("CORVID_PORT", "0").current_dir(dir);
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, data));
    Running(child, port)
}

/// What a call was answered: its status, whether it was a replay, its
/// media type and its body.
#[derive(Debug, Clone, PartialEq)]
struct Answered {
    status: u16,
    replayed: bool,
    media_type: Option<String>,
    body: Value,
}

fn call(port: u16, action: &str, input: Value, headers: &[(String, String)]) -> Answered {
    let (status, headers, body) = serve_support::request(port, "POST", &format!("/actions/{action}"), &input.to_string(), headers).expect("the server answers");
    let header = |name: &str| headers.iter().find(|(header, _)| header == name).map(|(_, value)| value.clone());
    Answered {
        status,
        replayed: header("idempotent-replayed").as_deref() == Some("true"),
        media_type: header("content-type").map(|value| value.split(';').next().unwrap_or_default().trim().to_string()),
        body,
    }
}

fn history(port: u16, person: &[(String, String)]) -> usize {
    let (_, _, history) = serve_support::request(port, "GET", "/__activity", "", person).expect("the server answers");
    history["activity"].as_array().map_or(0, Vec::len)
}

/// A data directory with two editors signed in; the headers each sends.
fn people(data: &Path) -> (Vec<(String, String)>, Vec<(String, String)>) {
    std::fs::create_dir_all(data).unwrap();
    (serve_support::seed_actor(data, "ana", "editor"), serve_support::seed_actor(data, "bo", "editor"))
}

fn keyed(person: &[(String, String)], key: &str) -> Vec<(String, String)> {
    serve_support::with(person, ("Idempotency-Key", key))
}

/// The calls both servers are held to, in order, and what each answered.
fn the_calls(port: u16, ana: &[(String, String)], bo: &[(String, String)]) -> Vec<Answered> {
    let move_3 = json!({"card": 3, "to": "Done"});
    vec![
        call(port, "move_card", move_3.clone(), &keyed(ana, "move-3-done")),
        call(port, "move_card", move_3.clone(), &keyed(ana, "move-3-done")),
        call(port, "move_card", json!({"card": 4, "to": "Done"}), &keyed(ana, "move-3-done")),
        call(port, "move_card", move_3.clone(), &keyed(bo, "move-3-done")),
        call(port, "ping", json!({}), &[("Idempotency-Key".to_string(), "p1".to_string())]),
        call(port, "ping", json!({}), &keyed(ana, "p-signed")),
        call(port, "move_card", move_3.clone(), &keyed(ana, "two words")),
        call(port, "move_card", move_3, ana),
    ]
}

/// A keyed call to the streaming action, sent twice with the same key; how
/// many calls the person's history holds after them; and the same call sent
/// without a key.
fn the_streamed_calls(port: u16, ana: &[(String, String)]) -> (Vec<Answered>, usize, Answered) {
    let keyed_calls = (0..2).map(|_| call(port, "count", json!({"from": 1}), &keyed(ana, "count-1"))).collect();
    let runs = history(port, ana);
    (keyed_calls, runs, call(port, "count", json!({"from": 1}), ana))
}

/// A keyed call sent while another process writes the store of kept
/// answers for longer than a call waits for it (five seconds): what it was
/// answered, and how many of the person's calls have run by then. Sent
/// after the store exists.
fn the_call_to_a_busy_store(port: u16, data: &Path, ana: &[(String, String)]) -> (Answered, usize) {
    let other = rusqlite::Connection::open(data.join("answered_calls.sqlite")).expect("the store is in the data directory");
    other.execute_batch("begin immediate").expect("the other process begins writing");
    let answered = call(port, "move_card", json!({"card": 9, "to": "Done"}), &keyed(ana, "move-9-done"));
    (answered, history(port, ana))
}

#[test]
fn both_servers_answer_a_retried_call_once_and_refuse_misuse_alike() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let (serve_data, built_data) = (dir.path().join("serve-state"), dir.path().join("built-state"));
    let (serve_ana, serve_bo) = people(&serve_data);
    let (built_ana, built_bo) = people(&built_data);

    let served = serve(dir.path(), &serve_data);
    let from_serve = the_calls(served.1, &serve_ana, &serve_bo);
    let serve_runs = (history(served.1, &serve_ana), history(served.1, &serve_bo));
    let serve_streamed = the_streamed_calls(served.1, &serve_ana);
    let serve_busy = the_call_to_a_busy_store(served.1, &serve_data, &serve_ana);
    drop(served);
    let server = built(dir.path(), &built_data);
    let from_built = the_calls(server.1, &built_ana, &built_bo);
    let built_runs = (history(server.1, &built_ana), history(server.1, &built_bo));
    let built_streamed = the_streamed_calls(server.1, &built_ana);
    let built_busy = the_call_to_a_busy_store(server.1, &built_data, &built_ana);

    let codes: Vec<(u16, bool, Option<&str>)> = from_serve.iter().map(|answer| (answer.status, answer.replayed, answer.body["error"].as_str())).collect();
    assert_eq!(
        codes,
        vec![
            (200, false, None),
            (200, true, None),
            (422, false, Some("idempotency_key_reused")),
            (200, false, None),
            (400, false, Some("retries_need_sign_in")),
            (400, false, Some("retries_need_sign_in")),
            (400, false, Some("invalid_idempotency_key")),
            (200, false, None),
        ],
        "{from_serve:#?}"
    );
    assert_eq!(from_serve[1].body, from_serve[0].body, "the retry gets the kept answer");
    assert_eq!(from_built, from_serve, "the built server answers each call as corvid serve does");
    assert_eq!(serve_runs, (2, 1), "ana's keyed call ran once, and her unkeyed call once more; bo's key is his own");
    assert_eq!(built_runs, serve_runs, "the built server ran each action as often as corvid serve");

    // A keyed call to an action that answers a stream is refused before it
    // runs: a stream is sent as it is made, and is not kept to be sent
    // again. Nothing is kept, so the same call again gets the same refusal,
    // not a replay, and the action runs only when sent without the key.
    let refusal = Answered {
        status: 400,
        replayed: false,
        media_type: Some("application/json".into()),
        body: json!({"error": "retry_key_on_a_stream", "detail": "a call that answers a stream cannot be retried by key; send it without `Idempotency-Key`"}),
    };
    let (keyed_calls, runs_after_keyed, unkeyed) = &serve_streamed;
    assert_eq!(keyed_calls, &vec![refusal.clone(), refusal], "corvid serve refuses a keyed call to a stream, twice alike");
    assert_eq!(*runs_after_keyed, serve_runs.0, "the refused calls neither ran nor were recorded");
    assert_eq!((unkeyed.status, unkeyed.media_type.as_deref()), (200, Some("text/event-stream")), "without a key the stream is sent: {unkeyed:?}");
    assert_eq!((&built_streamed.0, built_streamed.1), (&serve_streamed.0, serve_streamed.1), "the built server refuses as corvid serve does");
    assert_eq!((built_streamed.2.status, &built_streamed.2.media_type), (unkeyed.status, &unkeyed.media_type), "and streams the unkeyed call alike");

    // A keyed call that finds the store busy for the whole of its wait is
    // told so and is not run, so its caller can send it again: the store
    // is not broken, and nothing of the call was kept.
    let busy = Answered {
        status: 503,
        replayed: false,
        media_type: Some("application/json".into()),
        body: json!({"error": "store_busy", "detail": "the store that keeps answers for retried calls is busy, so this call was not run; send it again with the same `Idempotency-Key`"}),
    };
    assert_eq!(serve_busy, (busy, serve_runs.0 + 1), "corvid serve ran nothing more than ana's two calls and her one unkeyed stream");
    assert_eq!(built_busy, serve_busy, "the built server refuses as corvid serve does, and runs nothing");

    // Kept in the data directory, so a retry after a restart is still
    // answered once.
    drop(server);
    let server = built_again(dir.path(), &built_data);
    let after_restart = call(server.1, "move_card", json!({"card": 3, "to": "Done"}), &keyed(&built_ana, "move-3-done"));
    assert_eq!(after_restart, from_built[1], "kept across a restart");
    assert_eq!(history(server.1, &built_ana), 3, "still run once, with the one unkeyed stream");

    // What is kept never holds the caller's session.
    for data in [&serve_data, &built_data] {
        let kept = std::fs::read(data.join("answered_calls.sqlite")).expect("the store is in the data directory");
        let text = String::from_utf8_lossy(&kept);
        // Each person's session token and the names of the session and
        // CSRF cookies; a failure names which by its place, never its text.
        for (place, held) in ["token-ana", "token-bo", "corvid_session", "corvid_csrf"].iter().enumerate() {
            assert!(!text.contains(held), "the kept answers hold session text number {place}");
        }
    }
}

#[test]
fn retries_sent_at_once_to_a_built_server_run_the_action_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let data = dir.path().join("state");
    let (ana, _) = people(&data);
    let server = built(dir.path(), &data);
    let port = server.1;
    let answers: Vec<Answered> = std::thread::scope(|scope| {
        let calls: Vec<_> = (0..6).map(|_| scope.spawn(|| call(port, "move_card", json!({"card": 7, "to": "Done"}), &keyed(&ana, "burst")))).collect();
        calls.into_iter().map(|call| call.join().unwrap()).collect()
    });
    assert_eq!(history(port, &ana), 1, "six calls at once with one key ran the action once: {answers:#?}");
    for answer in &answers {
        match answer.status {
            200 => assert_eq!(answer.body, json!("moved 7 to Done"), "{answer:?}"),
            409 => assert_eq!(answer.body["error"], "retry_in_progress", "{answer:?}"),
            _ => panic!("a call at once with one key is run, replayed or told to retry: {answer:?}"),
        }
    }
}

/// A built server forgets an answer once its declared time has passed: the
/// next call with a key sweeps the kept answers older than
/// `retries answered for:`, so the store neither grows without end nor
/// keeps an action's answer longer than the source says. The first call's
/// row is aged in place, so the test does not wait a day.
#[test]
fn a_built_server_forgets_an_answer_once_its_time_has_passed() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let data = dir.path().join("state");
    let (ana, _) = people(&data);
    let server = built(dir.path(), &data);
    let port = server.1;
    assert_eq!(call(port, "move_card", json!({"card": 1, "to": "Done"}), &keyed(&ana, "old-call")).status, 200);
    let store = rusqlite::Connection::open(data.join("answered_calls.sqlite")).expect("the store is in the data directory");
    let kept = |key: &str| -> i64 { store.query_row("select count(*) from answered_calls where key = ?1", [key], |row| row.get(0)).unwrap() };
    assert_eq!(kept("old-call"), 1, "the first call's answer is kept");
    // Two days ago: past the 24 hours the program keeps answers for.
    store.execute("update answered_calls set started_ms = started_ms - 172800000 where key = 'old-call'", []).unwrap();
    assert_eq!(call(port, "move_card", json!({"card": 2, "to": "Done"}), &keyed(&ana, "new-call")).status, 200);
    assert_eq!(kept("old-call"), 0, "an answer past its time is forgotten");
    assert_eq!(kept("new-call"), 1, "an answer within its time is kept");
    // The old key is a first call again.
    let again = call(port, "move_card", json!({"card": 1, "to": "Done"}), &keyed(&ana, "old-call"));
    assert!(again.status == 200 && !again.replayed, "{again:?}");
}

/// A built server keeps an answer when the store is busy for longer than
/// one wait. Keeping runs once the action has run, so giving up would
/// leave the key held as running and let the action run again once it
/// counts as unfinished: opening the store shares the patience saving the
/// answer has, as `corvid serve`'s saving does. The keeping run is started
/// as the server starts it, while another writer holds the store for more
/// than one wait.
#[test]
fn a_built_server_keeps_an_answer_past_a_busy_store() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let data = dir.path().join("state");
    let (ana, _) = people(&data);
    let server = built(dir.path(), &data);
    // A first call makes the store; its row is then marked as running.
    assert_eq!(call(server.1, "move_card", json!({"card": 5, "to": "Done"}), &keyed(&ana, "kept-late")).status, 200);
    drop(server);
    let store = data.join("answered_calls.sqlite");
    rusqlite::Connection::open(&store)
        .unwrap()
        .execute_batch("update answered_calls set status = null, headers = null, body = null where key = 'kept-late'")
        .unwrap();
    let (actor, action): (String, String) = rusqlite::Connection::open(&store)
        .unwrap()
        .query_row("select actor_id, action from answered_calls where key = 'kept-late'", [], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap();

    // Another writer holds the store for longer than one wait.
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let holder = {
        let store = store.clone();
        std::thread::spawn(move || {
            let other = rusqlite::Connection::open(&store).unwrap();
            other.execute_batch("begin immediate").unwrap();
            held_tx.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(6500));
            other.execute_batch("commit").unwrap();
        })
    };
    held_rx.recv().unwrap();
    let runner = dir.path().join("target").join("bin").join(if cfg!(windows) { "main-routes.exe" } else { "main-routes" });
    let given = json!({ "call": { "actor": actor, "action": action, "key": "kept-late" }, "status": 200, "headers": [], "body": "Im1vdmVkIg" });
    let mut keeping = settings(&mut Command::new(&runner), &data)
        .env("CORVID_KEEP_ANSWER", "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("the runner starts");
    {
        use std::io::Write;
        keeping.stdin.take().unwrap().write_all(given.to_string().as_bytes()).unwrap();
    }
    let out = keeping.wait_with_output().unwrap();
    holder.join().unwrap();
    assert!(out.status.success(), "the answer is kept once the store is free: {}", String::from_utf8_lossy(&out.stderr));
    let status: Option<i64> = rusqlite::Connection::open(&store)
        .unwrap()
        .query_row("select status from answered_calls where key = 'kept-late'", [], |row| row.get(0))
        .unwrap();
    assert_eq!(status, Some(200), "the answer is kept");
}
