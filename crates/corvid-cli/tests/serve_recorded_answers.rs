//! `corvid serve` answers model calls as the project declares, read by the
//! same `load_recorded_answers` as `corvid run`: from `answers/` when
//! `[models] answers = "recorded"`, and from a model when `CORVID_ANSWERS`
//! is `live`. Serving canned answers is said on the startup banner.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY"];

const MAIN: &str = r#"traces: none

prompt summarize(notes: String) -> String:
    """
    Summarize: {notes}
    """

server notes_app:
    route GET "/summary" -> json String:
        return summarize("Buy milk.")
"#;

const ANSWER: &str = r#"{"asked": "Summarize: \"Buy milk.\"", "answer": "Milk is on the list."}"#;

struct Served {
    child: Child,
    port: u16,
    banner: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn project(dir: &Path) {
    std::fs::write(dir.join("corvid.toml"), "name = \"notes\"\nversion = \"0.1.0\"\n\n[models]\nanswers = \"recorded\"\n").unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src").join("main.cor"), MAIN).unwrap();
    std::fs::create_dir_all(dir.join("answers")).unwrap();
    std::fs::write(dir.join("answers").join("summarize.jsonl"), format!("{ANSWER}\n")).unwrap();
}

fn serve(env: &[(&str, &str)]) -> Served {
    let dir = tempfile::tempdir().unwrap();
    project(dir.path());
    let root = dir.path().to_path_buf();
    serve_project(dir, &root, env)
}

/// Serves the project at `root`, which lives inside `dir`.
fn serve_project(dir: tempfile::TempDir, root: &Path, env: &[(&str, &str)]) -> Served {
    let banner = dir.path().join("banner.txt");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_corvid"));
    cmd.arg("serve").arg("--for-tests")
        .arg(root.join("src").join("main.cor"))
        .arg("--listen")
        .arg("127.0.0.1:0")
        .current_dir(root)
        .stdout(Stdio::from(std::fs::File::create(&banner).unwrap()))
        .stderr(Stdio::null());
    for key in PROVIDER_KEYS.iter().chain(["CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM", "CORVID_MODEL"].iter()) {
        cmd.env_remove(key);
    }
    for (name, value) in env {
        cmd.env(name, value);
    }
    let mut served = Served { child: cmd.spawn().unwrap(), port: 0, banner, _dir: dir };
    // The banner is kept whole for the tests to read, so the port serve
    // bound itself is read from the file rather than from a pipe.
    let deadline = Instant::now() + Duration::from_secs(60);
    served.port = loop {
        let banner = std::fs::read_to_string(&served.banner).unwrap_or_default();
        let port = banner
            .lines()
            .find_map(|line| line.strip_prefix("corvid serve: listening on http://"))
            .and_then(|address| address.rsplit(':').next()?.trim().parse().ok());
        if let Some(port) = port {
            break port;
        }
        assert!(served.child.try_wait().unwrap().is_none(), "serve stopped before it listened: {banner}");
        assert!(Instant::now() < deadline, "server did not start: {banner}");
        std::thread::sleep(Duration::from_millis(100));
    };
    served
}

fn get(port: u16, path: &str) -> Option<(u16, String)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").ok()?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw).ok()?;
    let status = raw.lines().next()?.split_whitespace().nth(1)?.parse().ok()?;
    Some((status, raw.split("\r\n\r\n").nth(1).unwrap_or("").to_string()))
}

#[test]
fn a_recorded_project_answers_from_its_answers_with_no_key_and_says_so() {
    let served = serve(&[]);
    let (status, body) = get(served.port, "/summary").expect("request completes");
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("Milk is on the list."), "{body}");
    let banner = std::fs::read_to_string(&served.banner).unwrap();
    assert!(banner.contains("model calls answered from recorded answers"), "{banner}");
}

#[test]
fn live_answers_from_a_model_and_the_banner_says_nothing_of_recorded_answers() {
    let served = serve(&[
        ("CORVID_ANSWERS", "live"),
        ("CORVID_MODEL", "stand-in-model"),
        ("CORVID_TEST_MOCK_LLM", "1"),
        ("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"summarize": "A live summary."}"#),
    ]);
    let (status, body) = get(served.port, "/summary").expect("request completes");
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("A live summary."), "{body}");
    let banner = std::fs::read_to_string(&served.banner).unwrap();
    assert!(!banner.contains("recorded answers"), "{banner}");
    // It says which model answers instead.
    assert!(banner.contains("model calls go to stand-in-model"), "{banner}");
}

/// A program that asks a model, started with no model set, says so at
/// start: not first on the request that asks one.
#[test]
fn a_server_with_no_model_set_says_so_when_it_starts() {
    let served = serve(&[("CORVID_ANSWERS", "live")]);
    let banner = std::fs::read_to_string(&served.banner).unwrap();
    assert!(banner.contains("no model is set") && banner.contains("CORVID_MODEL"), "{banner}");
}

/// First run without an API key, in the browser (F3b): `corvid new site
/// --web && corvid serve` shows a page whose AI step is answered from the
/// project's recorded answers, with no account or key. The web starter
/// asks the question the plain starter asks, so this also holds the two
/// starters to one recorded answer.
#[test]
fn the_web_starters_page_shows_its_ai_step_with_no_key() {
    let dir = tempfile::tempdir().unwrap();
    let made = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["new", "site", "--web"]).current_dir(dir.path()).output().unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let root = dir.path().join("site");
    let served = serve_project(dir, &root, &[]);
    let (status, body) = get(served.port, "/").expect("request completes");
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("Hello, Corvid!"), "{body}");
    assert!(body.contains("Summary: The report is due Friday"), "the AI step, from the recorded answer: {body}");
    let banner = std::fs::read_to_string(&served.banner).unwrap();
    assert!(banner.contains("model calls answered from recorded answers"), "{banner}");
}
