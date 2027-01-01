//! A connector's error, query and multipart record, a record written with
//! its fields' names and an adjudicator's answer may be a type another file
//! declares. Each was refused, with a message that was not true: "its error
//! type must be an enum, got `FetchError`", of an enum.
//!
//! One program is written twice, with its types in its own file and
//! imported, and runs on the interpreter and as a built program. The
//! provider is a loopback HTTP proxy standing in for `api.example.com`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const KINDS: &str = r#"public type FetchError:
    | Missing
    | Unreachable(reason: String)

public type Search:
    term: String
    page: Int

public type Parts:
    title: String
    tags: List<String>

public type Point:
    x: Int
    y: Int where between(0, 9)

public type Verdict:
    contradiction: Bool
    why: String
"#;

const PROGRAM: &str = r#"effect http_read:
    cost: 1.0

type Stored:
    id: String

connector web:
    base_url: "http://api.example.com"
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation page(id: String) -> Result<Stored, FetchError> uses http_read:
        GET "/pages/{id}"
        on status 404 -> Missing
        on failure -> Unreachable
    operation find(q: Search) -> Stored uses http_read:
        GET "/find" query q

agent read(id: String) -> String uses http_read:
    return match page(id):
        Ok(stored) -> stored.id
        Err(Missing) -> "missing"
        Err(Unreachable(reason)) -> "unreachable, with a reason: " + (reason.length() > 0).to_string()

calc moved() -> String:
    y = 2
    p = Point { x: 1, y }
    q = Point { x: 5, ..p }
    return q.x.to_string() + " " + q.y.to_string() + " " + (p == Point(1, 2)).to_string()

agent main() -> String uses http_read:
    search = Search { term: "tea", page: 2 }
    fetched = read("here") + ", " + read("gone") + ", " + read("broken")
    return fetched + ", " + find(search).id + ", " + moved()
"#;

const ANSWER: &str = "here, missing, unreachable, with a reason: true, tea and 2, 5 2 true";

/// Native code sends no multipart body yet, whoever declares its record.
const UPLOAD: &str = r#"effect http_read:
    cost: 1.0

type Stored:
    id: String

connector web:
    base_url: "http://api.example.com"
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation put(parts: Parts) -> Stored uses http_read:
        POST "/parts" multipart parts

agent main() -> String uses http_read:
    return put(Parts { title: "March", tags: ["a", "b"] }).id
"#;

const DEBATE: &str = r#"prompt argue_for(q: String) -> String:
    """Propose {q}"""

prompt argue_against(said: String) -> String:
    """Challenge {said}"""

prompt judge(said: String, against: String) -> Verdict:
    """Judge {said} {against}"""

prompt debate(q: String) -> Verdict:
    adversarial:
        propose: argue_for
        challenge: argue_against
        adjudicate: judge
    """Debate {q}"""

agent main() -> String:
    verdict = debate("Is tea better?")
    return verdict.contradiction.to_string() + ": " + verdict.why
"#;

/// `program` with the types declared in its own file, and imported.
fn both_ways(program: &str, used: &str) -> [(&'static str, String); 2] {
    [("declared here", format!("{}\n{program}", KINDS.replace("public ", ""))), ("imported", format!("import \"./kinds\" use {used}\n\n{program}"))]
}

fn project(source: &str) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("kinds.cor"), KINDS).unwrap();
    std::fs::write(project.path().join("main.cor"), source).unwrap();
    std::fs::write(project.path().join("corvid.toml"), "[http]\nallow = [\"api.example.com\"]\n").unwrap();
    project
}

/// The provider: what it answers depends on the address asked for.
fn provider() -> String {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { continue };
            let mut reader = BufReader::new(socket);
            let (mut first, mut length) = (String::new(), 0usize);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if first.is_empty() {
                    first = line.trim().to_string();
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let body = String::from_utf8_lossy(&body);
            let (status, id) = if first.contains("/pages/gone") {
                ("404 Not Found", "")
            } else if first.contains("/pages/broken") {
                ("500 Internal Server Error", "")
            } else if first.contains("/find?") && first.contains("term=tea") && first.contains("page=2") {
                ("200 OK", "tea and 2")
            } else if first.contains("/parts") && body.contains("name=\"title\"") && body.matches("name=\"tags\"").count() == 2 {
                ("200 OK", "every part")
            } else if first.contains("/pages/here") {
                ("200 OK", "here")
            } else {
                ("200 OK", "not what was asked for")
            };
            let reply = serde_json::json!({ "id": id }).to_string();
            let _ = write!(reader.get_mut(), "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}", reply.len());
        }
    });
    address
}

fn corvid(dir: &Path, args: &[&str], proxy: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(dir)
        .args(args)
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
        .env("HTTP_PROXY", proxy)
        .env("http_proxy", proxy)
        .env("NO_PROXY", "")
        .env("no_proxy", "")
        .env_remove("CORVID_HTTP_ALLOW")
        .env_remove("CORVID_CONNECTOR_MODE")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// Runs `program` both ways on each of `targets`, and holds it to `answer`.
fn answers(program: &str, used: &str, targets: &[&str], answer: &str) {
    let proxy = provider();
    for (way, source) in both_ways(program, used) {
        let project = project(&source);
        for target in targets {
            let ran = corvid(project.path(), &["run", "main.cor", "--target", target, "--mode", "real"], &proxy);
            let error = String::from_utf8_lossy(&ran.stderr);
            assert!(ran.status.success(), "{way}, {target}: {error}");
            assert_eq!(String::from_utf8_lossy(&ran.stdout).trim_end(), answer, "{way}, {target}: {error}");
        }
    }
}

#[test]
fn a_connector_and_a_named_record_take_an_imported_type_on_both_engines() {
    answers(PROGRAM, "FetchError, Search, Point", &["interp", "native"], ANSWER);
}

#[test]
fn a_multipart_body_is_an_imported_record() {
    answers(UPLOAD, "Parts", &["interp"], "every part");
}

#[test]
fn an_adjudicator_answers_with_an_imported_record_on_both_engines() {
    let replies = serde_json::json!({
        "argue_for": ["It wakes you."],
        "argue_against": ["Coffee wakes you more."],
        "judge": [{ "contradiction": true, "why": "coffee has more caffeine" }],
    });
    for (way, source) in both_ways(DEBATE, "Verdict") {
        let project = project(&source);
        for target in ["interp", "native"] {
            let ran = Command::new(env!("CARGO_BIN_EXE_corvid"))
                .args(["run", "--target", target, "main.cor"])
                .current_dir(project.path())
                .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
                .env("CORVID_TEST_MOCK_LLM", "1")
                .env("CORVID_MODEL", "mock-1")
                .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
                .stdin(Stdio::null())
                .output()
                .unwrap();
            let error = String::from_utf8_lossy(&ran.stderr);
            assert!(ran.status.success(), "{way}, {target}: {error}");
            assert_eq!(String::from_utf8_lossy(&ran.stdout).trim_end(), "true: coffee has more caffeine", "{way}, {target}: {error}");
        }
    }
}

/// What is wrong in an imported type is still said, and of the right thing.
#[test]
fn an_imported_type_that_does_not_fit_is_still_refused() {
    for (line, said) in [
        ("    p = Point { x: 1 }\n    return p.x\n", "missing field(s) `y`"),
        ("    p = Point { x: 1, z: 2 }\n    return p.x\n", "has no field named `z`"),
        ("    p = Point { x: 1, y: 12 }\n    return p.x\n", "9"),
        ("    p = Point { x: \"one\", y: 2 }\n    return p.x\n", "String"),
    ] {
        let project = project(&format!("import \"./kinds\" use Point\n\nagent main() -> Int:\n{line}"));
        let checked = corvid(project.path(), &["check", "main.cor"], "");
        let text = format!("{}{}", String::from_utf8_lossy(&checked.stdout), String::from_utf8_lossy(&checked.stderr));
        assert!(!checked.status.success() && text.contains(said), "{line}: {text}");
    }
}
