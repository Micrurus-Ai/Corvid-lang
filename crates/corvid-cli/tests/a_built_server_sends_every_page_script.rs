//! A built server sends a page what `corvid serve` sends it: the fixed
//! scripts a page loads and the form-controls script, the same bytes at the
//! same addresses and attached by the same rule, and a page that moves the
//! browser on answered `303` with where to. The same
//! requests go to both servers and the answers are compared whole.

mod serve_support;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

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
    let mut command = Command::new(server_binary(project));
    command.env("CORVID_SERVE_DATA_DIR", project.join("built-state"))
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_PORT", "0")
        .current_dir(project)
        .stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (Guard(child), port)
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

/// A `GET` of `path` answered as bytes: its status, its headers with
/// lowercase names, and its body as sent.
fn raw_bytes(port: u16, path: &str) -> (u16, Vec<(String, String)>, Vec<u8>) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect");
    write!(stream, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    let end = answer.windows(4).position(|w| w == b"\r\n\r\n").expect("a head") + 4;
    let head = String::from_utf8_lossy(&answer[..end]).to_string();
    let mut lines = head.lines();
    let status = lines.next().and_then(|line| line.split(' ').nth(1)).and_then(|code| code.parse().ok()).expect("a status");
    let headers: Vec<(String, String)> = lines.filter_map(|line| line.split_once(':')).map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string())).collect();
    assert!(!headers.iter().any(|(name, value)| name == "transfer-encoding" && value.contains("chunked")), "a whole body: {headers:?}");
    (status, headers, answer[end..].to_vec())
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

/// A project with its own compiled event scripts (the browser half of
/// `src/events.cor`) is sent them by a built server as by `corvid serve`:
/// the same bytes at the same addresses, each with its type, and each page
/// given the script the one rule picks, the smaller `events.quantity.js`
/// for a page whose only controls are quantities. The default script is
/// never sent in their place, which would drop the program's handlers.
#[test]
fn a_project_with_its_own_compiled_event_scripts_is_sent_them_by_both_servers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path();
    std::fs::create_dir_all(project.join("src")).unwrap();
    let program = format!(
        "{PROGRAM}\n    route GET \"/order\" -> html:\n        return ui.interactive_page(\"Order\", [ui.quantity_field(\"Cups\", \"cups\", 1, \"double\", \"Total\", 2)])\n"
    );
    std::fs::write(project.join("src").join("main.cor"), program).unwrap();
    let compiled = project.join("target").join("wasm");
    std::fs::create_dir_all(&compiled).unwrap();
    let events = "export const handlers = \"the project's own\";\n";
    let quantity = "export const quantity = \"the project's own\";\n";
    let wasm: &[u8] = b"\0asm\x01\0\0\0 the project's own bytes";
    std::fs::write(compiled.join("events.js"), events).unwrap();
    std::fs::write(compiled.join("events.quantity.js"), quantity).unwrap();
    std::fs::write(compiled.join("events.wasm"), wasm).unwrap();
    let built = corvid(project).args(["build", "src/main.cor", "--target=server"]).output().unwrap();
    assert!(built.status.success(), "{}{}", String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));

    let (_served, served) = start_served(project);
    let (_built, built) = start_built(project);
    for path in ["/counter", "/order", "/target/wasm/events.js", "/target/wasm/events.quantity.js"] {
        assert_eq!(get(served, path), get(built, path), "{path}");
    }
    assert_eq!(get(built, "/target/wasm/events.js").body, events);
    assert_eq!(get(built, "/target/wasm/events.quantity.js").body, quantity);
    // The module's bytes arrive as they were built, as a module.
    for port in [served, built] {
        let (status, headers, bytes) = raw_bytes(port, "/target/wasm/events.wasm");
        assert_eq!((status, bytes.as_slice()), (200, wasm), "port {port}");
        assert!(headers.iter().any(|(name, value)| name == "content-type" && value == "application/wasm"), "{headers:?}");
    }
    let tag = |name: &str, bytes: &[u8]| corvid_runtime::page_forms::script_tag(name, bytes);
    let counter = get(built, "/counter").body;
    assert!(counter.contains(&tag("events.js", events.as_bytes())), "the page with controls loads the project's script: {counter}");
    let order = get(built, "/order").body;
    assert!(order.contains(&tag("events.quantity.js", quantity.as_bytes())), "a page of quantities loads the smaller script: {order}");
}

/// A program that answers a compiled script's address itself is refused,
/// in `corvid serve`'s words: the server cannot send both.
#[test]
fn a_program_that_answers_a_compiled_scripts_address_is_refused_in_corvid_serves_words() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path();
    std::fs::create_dir_all(project.join("src")).unwrap();
    let program = format!("{PROGRAM}\n    route GET \"/target/wasm/events.wasm\" -> html:\n        return \"mine\"\n");
    std::fs::write(project.join("src").join("main.cor"), program).unwrap();
    let compiled = project.join("target").join("wasm");
    std::fs::create_dir_all(&compiled).unwrap();
    std::fs::write(compiled.join("events.js"), "export {};\n").unwrap();
    std::fs::write(compiled.join("events.wasm"), b"\0asm").unwrap();
    let built = corvid(project).args(["build", "src/main.cor", "--target=server"]).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));
    assert!(!built.status.success(), "{said}");
    let words = corvid_driver::project_event_scripts::asset_route_taken("/target/wasm/events.wasm");
    assert!(said.contains(&words), "{said}");
    assert!(!server_binary(project).exists(), "no server is written: {said}");
    let served = corvid(project).args(["serve", "src/main.cor", "--listen", "127.0.0.1:0"]).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&served.stdout), String::from_utf8_lossy(&served.stderr));
    assert!(!served.status.success() && said.contains(&words), "{said}");
}
