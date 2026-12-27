//! Where a built server keeps sign-ins, approvals and held requests is its
//! operator's choice, never a default: `CORVID_SERVE_DATA_DIR` keeps them,
//! `CORVID_SERVE_STATE=memory` keeps them only while it runs, and with
//! neither, both, or another value it refuses to start, naming both.
//! Told to keep nothing, it signs people in and answers them as
//! `corvid serve` does, says what serve says at start, checks CSRF tokens
//! with the secret it keeps for the run, answers a retried call once for
//! as long as it runs, and removes its directory when it stops.

mod serve_support;

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde_json::Value;

const NOTES: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")

traces: none

action note(text: String) -> String requires authenticated:
    return text

server notes:
    retries answered for: 1 hour

    route GET "/notes" -> json String requires authenticated:
        return "kept"
"#;

const PROVIDER: [(&str, &str); 3] = [("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id"), ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"), ("CORVID_PUBLIC_URL", "http://127.0.0.1")];

struct Running {
    child: Child,
    port: u16,
    /// What the server printed about what it keeps.
    kept_line: String,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), NOTES).unwrap();
    dir
}

fn clean(command: &mut Command) -> &mut Command {
    command.env_remove("CORVID_SERVE_DATA_DIR").env_remove("CORVID_SERVE_STATE").env_remove("CORVID_CSRF_SECRET").envs(PROVIDER)
}

/// Start `command`, read its port and the line it prints about what it
/// keeps, and keep reading what it prints after.
fn run(command: &mut Command) -> Running {
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().expect("start the server");
    let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let mut port = None;
    let mut kept_line = None;
    while port.is_none() || kept_line.is_none() {
        let line = lines.next().unwrap_or_else(|| panic!("the server stopped before it said what it keeps")).unwrap();
        if let Some(address) = line.strip_prefix("corvid serve: listening on http://").or_else(|| line.strip_prefix("listening: http://")) {
            port = address.rsplit(':').next().and_then(|port| port.trim().parse().ok());
        } else if line.contains("sign-ins, approvals and held requests") {
            kept_line = Some(line);
        }
    }
    std::thread::spawn(move || lines.for_each(drop));
    Running { child, port: port.unwrap(), kept_line: kept_line.unwrap() }
}

/// The directory a built server makes for its run.
fn its_own_directory(server: &Running) -> PathBuf {
    std::env::temp_dir().join(format!("corvid-main_server-{}", server.child.id()))
}

fn answers(port: u16, headers: &[(String, String)]) -> Vec<(u16, Value)> {
    [("GET", "/notes", ""), ("POST", "/actions/note", r#"{"text": "hello"}"#)]
        .into_iter()
        .flat_map(|(method, path, body)| {
            [vec![], headers.to_vec()].into_iter().map(move |headers| {
                let (status, _, answer) = serve_support::request(port, method, path, body, &headers).unwrap_or_else(|| panic!("{method} {path}: no answer"));
                (status, answer)
            })
        })
        .collect()
}

#[test]
fn a_built_server_told_to_keep_nothing_signs_people_in_as_corvid_serve_does() {
    // `corvid serve` with no directory says what it keeps; signing someone
    // in by hand needs a directory, so its answers are read with one.
    let quiet = project();
    let serve_says = run(clean(Command::new(env!("CARGO_BIN_EXE_corvid")).args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(quiet.path()))).kept_line.clone();

    let served_project = project();
    let state = served_project.path().join("state");
    let served = run(clean(Command::new(env!("CARGO_BIN_EXE_corvid")).args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(served_project.path()))
        .env("CORVID_SERVE_DATA_DIR", &state)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET));
    let served_omar = serve_support::seed_actor_with(&state, "omar", None);
    let served_answers = answers(served.port, &served_omar);

    // The built server: told to keep nothing, with no CSRF secret given.
    let built_project = project();
    let built = run(clean(&mut serve_support::built_server(built_project.path())).env("CORVID_SERVE_STATE", "memory"));
    let own = its_own_directory(&built);
    assert!(own.is_dir(), "the built server keeps this run's sign-ins in {}", own.display());
    // Only the server's user reads it, by the runtime's own check: `0700`
    // on Unix, an access list for that user alone on Windows.
    assert_eq!(corvid_runtime::private_dir::others_can_read(&own), Ok(false), "only the server's user reads {}", own.display());
    let kept_secret = std::fs::read_to_string(own.join("csrf-secret")).expect("the CSRF secret it keeps for this run");
    let headers = serve_support::seed_session_checked_with(&own, "omar", "public", None, 9_000_000_000_000, kept_secret.trim().as_bytes());
    let built_answers = answers(built.port, &headers);

    assert_eq!(built.kept_line, serve_says, "the built server says what corvid serve says when it keeps nothing");
    assert_eq!(served_answers.iter().map(|(status, _)| *status).collect::<Vec<_>>(), vec![401, 200, 401, 200], "{served_answers:#?}");
    assert_eq!(built_answers, served_answers, "the built server answers a signed-in person as corvid serve does");

    // A retried call is answered once while the server runs, its answer
    // kept in the directory made for this run, as `corvid serve` keeps it
    // in memory when it keeps nothing (and on disk here, where it has a
    // directory so a person can be signed in by hand).
    let retried = |port: u16, headers: &[(String, String)]| {
        let keyed = serve_support::with(headers, ("Idempotency-Key", "note-1"));
        (0..2)
            .map(|_| {
                let (status, answer_headers, body) = serve_support::request(port, "POST", "/actions/note", r#"{"text": "once"}"#, &keyed).expect("an answer");
                let replayed = answer_headers.iter().any(|(name, value)| name == "idempotent-replayed" && value == "true");
                (status, replayed, body)
            })
            .collect::<Vec<_>>()
    };
    let built_retried = retried(built.port, &headers);
    assert_eq!(built_retried.iter().map(|(status, replayed, _)| (*status, *replayed)).collect::<Vec<_>>(), vec![(200, false), (200, true)], "{built_retried:?}");
    assert_eq!(built_retried, retried(served.port, &served_omar), "the built server answers a retried call as corvid serve does");
    assert!(own.join("answered_calls.sqlite").is_file(), "kept in the run's own directory, which is removed when the server stops");
}

/// A stop sent as soon as the server has said it is listening is heard,
/// on every start: the server listens for it before it prints the line,
/// so the stop never meets the default action, which would end it without
/// removing its directory. Eight starts, because a stop that arrives before
/// the server listens for it loses only sometimes.
#[cfg(unix)]
#[test]
fn a_built_server_told_to_keep_nothing_removes_its_directory_when_it_stops() {
    let dir = project();
    let binary = serve_support::built_server(dir.path()).get_program().to_owned();
    for start in 1..=8 {
        let mut command = Command::new(&binary);
        command.env("CORVID_PORT", "0").current_dir(dir.path());
        let mut built = run(clean(&mut command).env("CORVID_SERVE_STATE", "memory"));
        let own = its_own_directory(&built);
        assert!(own.is_dir(), "start {start}");
        let stopped = Command::new("kill").args(["-TERM", &built.child.id().to_string()]).status().unwrap();
        assert!(stopped.success());
        let status = built.child.wait().unwrap();
        assert!(status.success(), "start {start}: it stops gracefully: {status}");
        assert!(!own.exists(), "start {start}: {} is removed when the server stops", own.display());
    }
}

fn refusal(dir: &Path, settings: &[(&str, &str)]) -> String {
    let out = clean(&mut serve_support::built_server(dir)).envs(settings.iter().copied()).stdin(Stdio::null()).output().unwrap();
    assert!(!out.status.success(), "{settings:?}: the server must not start");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn a_built_server_refuses_to_start_until_told_what_to_keep() {
    let dir = project();
    let said = refusal(dir.path(), &[("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)]);
    assert!(said.contains("`CORVID_SERVE_DATA_DIR` is not set: where sign-ins, approvals and held requests are kept is not chosen"), "{said}");
    assert!(said.contains("`CORVID_SERVE_STATE=memory`"), "both choices are named: {said}");

    let state = dir.path().join("state");
    let state = state.to_str().unwrap();
    let said = refusal(dir.path(), &[("CORVID_SERVE_DATA_DIR", state), ("CORVID_SERVE_STATE", "memory")]);
    assert!(said.contains("`CORVID_SERVE_DATA_DIR` and `CORVID_SERVE_STATE=memory` are both set"), "{said}");

    let said = refusal(dir.path(), &[("CORVID_SERVE_STATE", "disk")]);
    assert!(said.contains("`CORVID_SERVE_STATE` is `disk`, and its one value is `memory`"), "{said}");
}
