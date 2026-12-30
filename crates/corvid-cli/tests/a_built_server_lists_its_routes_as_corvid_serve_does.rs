//! A built server lists the routes it serves as it starts, in the lines
//! `corvid serve` prints, from the one function both call
//! (`corvid_driver::start_routes`). `corvid serve`'s lines are the ones it
//! printed before that function existed, byte for byte. Every path either
//! server lists is one it answers: asked of each server, none is a 404.

mod serve_support;

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PROGRAM: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        reviewer: "approvals.decide"
    delegation: up_to 8 hours

traces: none

action pin_card(card: Int, by: Caller) -> String requires permission("board.edit"):
    assistants: allow "Pin a card to the top of its column."
    return by.id + " pinned it"

action hide_card(card: Int) -> Int requires permission("board.edit"):
    return card

@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action wipe_column(column: Int) -> Int requires permission("board.edit"):
    assistants: allow "Clear a column."
    approve WipeColumn(column)
    return column

server board:
    route GET "/cards" -> json Int:
        return 3

agent main() -> String:
    return "board"
"#;

/// What `corvid serve` printed for this program before the list was one
/// function, copied from its output.
const LISTED: &[&str] = &[
    "  GET    /cards",
    "  POST   /actions/pin_card",
    "  POST   /actions/hide_card",
    "  POST   /actions/wipe_column  (can wait for approval: answers 202 while it waits)",
    "  POST   /mcp                         -> assistant tools (MCP); each call waits for its person",
    "  POST   /__confirmations/<id>/confirm|decline -> the person decides their assistant's call",
    "  GET    /__approvals                -> pending approvals: a page for approvers, JSON for programs",
    "  GET    /__approvals/<id>           -> fetch one pending approval",
    "  POST   /__approvals/<id>/approve   -> approve + re-execute the original request",
    "  POST   /__approvals/<id>/deny      -> deny + drop the pending invocation",
    "  GET    /.well-known/corvid         -> the Application Contract",
    "  GET    /openapi.json               -> OpenAPI 3.1",
    "  GET    /auth/<provider>/login      -> begin OAuth login (PKCE + state + nonce)",
    "  GET    /auth/<provider>/callback   -> complete login, issue a session cookie",
    "  POST   /auth/logout                -> revoke the session + clear the cookie",
    "  GET    /auth/session               -> the current authenticated actor",
];

struct Running(Child, u16, serve_support::Said);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn settings<'a>(command: &'a mut Command, data: &Path) -> &'a mut Command {
    command
        .stderr(Stdio::null())
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
}

fn start(mut command: Command, data: &Path) -> Running {
    let (child, port, said) = serve_support::serve_on_its_own_port_saying(settings(&mut command, data));
    Running(child, port, said)
}

/// The route lines a server printed as it started.
fn listed(server: &Running) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !server.2.contains("/auth/session") && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    let methods = ["GET", "POST", "PUT", "PATCH", "DELETE"];
    server
        .2
        .to_string()
        .lines()
        .filter(|line| line.strip_prefix("  ").and_then(|rest| rest.split_whitespace().next()).is_some_and(|word| methods.contains(&word)))
        .map(str::to_string)
        .collect()
}

/// A request for each listed path, with a value in each named part.
fn asked(line: &str) -> (String, String) {
    let mut words = line.split_whitespace();
    let method = words.next().expect("a method").to_string();
    let path = words.next().expect("a path").replace("<id>", "0").replace("<provider>", "google").replace("confirm|decline", "confirm");
    (method, path)
}

#[test]
fn a_built_server_lists_the_routes_corvid_serve_lists_and_answers_each() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    let built = serve_support::built_server(dir.path());
    for (name, command) in [("corvid serve", serve), ("the built server", built)] {
        let data = tempfile::tempdir().unwrap();
        let server = start(command, data.path());
        let lines = listed(&server);
        assert_eq!(lines, LISTED, "{name} lists: {}", server.2);
        for line in &lines {
            let (method, path) = asked(line);
            let (status, _, body) = serve_support::request(server.1, &method, &path, "{}", &[]).unwrap_or_else(|| panic!("{name}: no answer to {method} {path}"));
            assert_ne!(status, 404, "{name} lists `{line}` and does not answer {method} {path}: {body}");
        }
    }
}
