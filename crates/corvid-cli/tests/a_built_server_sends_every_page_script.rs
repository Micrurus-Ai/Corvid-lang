//! A built server sends a page what `corvid serve` sends it: the fixed
//! scripts a page loads and the form-controls script, the same bytes at the
//! same addresses and attached by the same rule, and a page that moves the
//! browser on answered `303` with where to. The same
//! requests go to both servers and the answers are compared whole.

mod serve_support;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PROGRAM: &str = r#"import "std:ui" as ui

traces: none

server shop:
    route GET "/" -> html:
        return ui.page("Shop", [ui.link("Lookout", "/lookout")])

    route GET "/lookout" -> html:
        return ui.redirect_page("en", "Lookout", "/search?term=owls&limit=5")

    route GET "/away" -> html:
        return ui.redirect_page("en", "Away", "https://example.com/")

    route GET "/counter" -> html:
        return ui.interactive_page("Counter", [ui.state_output("count", "Count")])
"#;

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn corvid(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE");
    command
}

fn start_served(project: &Path) -> (Guard, u16) {
    let mut command = corvid(project);
    command
        .args(["serve", "src/main.cor", "--listen", "127.0.0.1:0"])
        .env("CORVID_SERVE_DATA_DIR", project.join("served-state"))
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .stderr(Stdio::null());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
}

fn server_binary(project: &Path) -> PathBuf {
    project.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" })
}

fn start_built(project: &Path) -> (Guard, u16) {
    let child = Command::new(server_binary(project))
        .env("CORVID_SERVE_DATA_DIR", project.join("built-state"))
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_PORT", "0")
        .current_dir(project)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("start the built server");
    let mut child = Guard(child);
    let mut reader = BufReader::new(child.0.stdout.take().expect("server stdout"));
    let mut line = String::new();
    let start = Instant::now();
    while line.is_empty() && start.elapsed() < Duration::from_secs(20) {
        reader.read_line(&mut line).expect("read the listening line");
    }
    let addr = line.trim().strip_prefix("listening: http://").unwrap_or_else(|| panic!("unexpected server stdout line: {line:?}"));
    let port = addr.rsplit(':').next().and_then(|port| port.parse().ok()).expect("a port");
    (child, port)
}

/// What one request was answered: its status, its media type, where it
/// sends the browser, and its body as text.
#[derive(Debug, PartialEq)]
struct Answer {
    status: u16,
    content_type: Option<String>,
    location: Option<String>,
    body: String,
}

fn get(port: u16, path: &str) -> Answer {
    let headers = vec![("Accept".to_string(), "text/html,*/*".to_string())];
    let (status, answered, value) = serve_support::request_as(port, "GET", path, "text/plain", "", &headers).expect("the server answers");
    let header = |name: &str| answered.iter().find(|(found, _)| found == name).map(|(_, value)| value.clone());
    let body = value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string());
    Answer { status, content_type: header("content-type"), location: header("location"), body }
}

#[test]
fn a_built_server_sends_the_page_scripts_and_moves_a_page_on_as_corvid_serve_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path();
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src").join("main.cor"), PROGRAM).unwrap();
    let built = corvid(project).args(["build", "src/main.cor", "--target=server"]).output().unwrap();
    assert!(built.status.success(), "{}{}", String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));

    let (_served, served) = start_served(project);
    let (_built, built) = start_built(project);

    let mut paths: Vec<String> = corvid_runtime::page_scripts::FIXED_SCRIPTS.iter().map(|script| script.path()).collect();
    paths.extend(["/lookout", "/away", "/counter", "/target/wasm/events.js"].map(str::to_string));
    for path in &paths {
        let (from_serve, from_build) = (get(served, path), get(built, path));
        assert_eq!(from_serve, from_build, "{path}");
    }

    // Each script is its own bytes, sent as a script.
    for script in corvid_runtime::page_scripts::FIXED_SCRIPTS {
        let answer = get(built, &script.path());
        assert_eq!((answer.status, answer.body.as_str()), (200, script.body), "{}", script.name);
        assert_eq!(answer.content_type.as_deref(), Some("text/javascript; charset=utf-8"), "{}", script.name);
    }
    // A page that moves on to an address of this application is a redirect
    // a program follows, the page still its body for a reader with none.
    let lookout = get(built, "/lookout");
    assert_eq!((lookout.status, lookout.location.as_deref()), (303, Some("/search?term=owls&limit=5")));
    assert!(lookout.body.contains("data-corvid-moved"), "{}", lookout.body);
    // A page with controls loads the form-controls script by its digest,
    // the entry `std:ui` wrote replaced, as under `corvid serve`.
    let counter = get(built, "/counter");
    assert!(counter.body.contains(r#"integrity="sha256-"#) && counter.body.contains(r#"src="/target/wasm/events.js""#), "{}", counter.body);
    assert_eq!(get(built, "/target/wasm/events.js").body, corvid_driver::FORM_CONTROLS_JS);
    // One that moves on to another site stays a page: no server sends a
    // header to an address the program computed elsewhere.
    let away = get(built, "/away");
    assert_eq!((away.status, away.location.as_deref()), (200, None));
}

/// A project whose own event scripts are compiled is refused by name: a
/// built server cannot send them yet, and the default script in their place
/// would quietly drop the program's handlers.
#[test]
fn a_project_with_its_own_compiled_event_scripts_is_refused_by_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path();
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src").join("main.cor"), PROGRAM).unwrap();
    let compiled = project.join("target").join("wasm");
    std::fs::create_dir_all(&compiled).unwrap();
    std::fs::write(compiled.join("events.js"), "export {};\n").unwrap();
    let built = corvid(project).args(["build", "src/main.cor", "--target=server"]).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));
    assert!(!built.status.success(), "{said}");
    assert!(said.contains("has its own compiled event scripts") && said.contains("events.js"), "{said}");
    assert!(said.contains("corvid serve"), "the refusal names what works instead: {said}");
    assert!(!server_binary(project).exists(), "no server is written: {said}");
}
