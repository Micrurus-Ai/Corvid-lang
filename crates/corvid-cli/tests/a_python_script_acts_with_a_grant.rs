//! A Python script calls an app with a person's grant, through the
//! generated client, alike against `corvid serve` and a built server. The
//! grant gives it the actions it names at `allow` and nothing else, and
//! revoking the grant stops the script's next call.
//!
//! The grant's token goes to actions only, never over plain HTTP to
//! another machine, never through a proxy on the way to this one, and
//! never into an error message.

mod serve_support;

use serde_json::json;
use std::path::Path;
use std::process::{Child, Command};

const PROGRAM: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours

action pin_card(card: Int) -> Result<Int, String> requires permission("board.edit"):
    assistants: allow "Pin a card to the top of its column."
    if card > 100:
        return Err("no such card")
    return Ok(card)

action tag_card(card: Int) -> Int requires permission("board.edit"):
    assistants: confirm "Tag a card."
    return card

action hide_card(card: Int) -> Int requires permission("board.edit"):
    return card

traces: none

server board:
    route GET "/count" -> json Int:
        return 3

    route GET "/actions/history" -> json Int:
        return 4
"#;

/// Every call prints one line, so two servers' lines can be compared.
const SCRIPT: &str = r#"
import os
from models import CorvidClient, CorvidHTTPError

token = os.environ["GRANT"]
client = CorvidClient(os.environ["APP_URL"], grant=token + "\n")
for call in (lambda: client.pin_card(7), lambda: client.pin_card(101), lambda: client.tag_card(7),
             lambda: client.hide_card(7), lambda: client.get_count()):
    try:
        print(call())
    except CorvidHTTPError as error:
        assert token not in str(error)
        print(error)
"#;

/// What the client sends where, seen by a server of the script's own, and
/// what it refuses to be made with.
const SENT: &str = r#"
from http.server import BaseHTTPRequestHandler, HTTPServer
from threading import Thread
from models import CorvidClient

seen = {}

class Answer(BaseHTTPRequestHandler):
    def answer(self):
        self.rfile.read(int(self.headers.get("Content-Length") or 0))
        seen[self.path] = self.headers.get("Authorization")
        body = b'{"tag": "ok", "ok": 1}' if self.path == "/actions/pin_card" else b"1"
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    do_GET = do_POST = answer
    def log_message(self, *args):
        pass

server = HTTPServer(("127.0.0.1", 0), Answer)
Thread(target=server.serve_forever, daemon=True).start()
client = CorvidClient(f"http://127.0.0.1:{server.server_port}", grant="cdg_secret")
client.pin_card(1)
client.get_count()
client.get_actions_history()
assert seen == {"/actions/pin_card": "Bearer cdg_secret", "/count": None, "/actions/history": None}, seen

CorvidClient("https://app.example", grant="cdg_secret")
CorvidClient("http://localhost:8080", grant="cdg_secret")
CorvidClient("http://[::1]:8080", grant="cdg_secret")
for address, options, why in (
    ("http://app.example", {"grant": "cdg_secret"}, "https://"),
    ("http://127.0.0.1.app.example", {"grant": "cdg_secret"}, "https://"),
    ("http://127.0.0.1@app.example", {"grant": "cdg_secret"}, "https://"),
    ("https://app.example", {"grant": ""}, "empty"),
    ("https://app.example", {"grant": "cdg_secret\nX-Other: 1"}, "not a token"),
    ("https://app.example", {"grant": "cdg_secret", "session": "s"}, "not both"),
    ("https://app.example", {"grant": "cdg_secret", "csrf": "c"}, "not both"),
):
    try:
        CorvidClient(address, **options)
    except ValueError as error:
        assert why in str(error) and "cdg_secret" not in str(error), error
    else:
        raise AssertionError(f"{address} {options} was accepted")
"#;

/// A server, stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(command: &mut Command, data: &Path) -> Running {
    let (child, port) = serve_support::serve_on_its_own_port(
        command
            .env("CORVID_SERVE_DATA_DIR", data)
            .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"),
    );
    Running(child, port)
}

/// The program and its generated Python client, in a directory of their own.
fn app() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let made = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["generate", "sdk", "main.cor", "--language", "python", "--out", "sdk"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    dir
}

/// Run `script` beside the generated client, and what it printed. A proxy
/// that nothing answers at stands in its environment, so a call that went
/// through one would fail.
fn python(dir: &Path, script: &str, settings: &[(&str, &str)]) -> String {
    let ran = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["-c", script])
        .current_dir(dir.join("sdk"))
        .env_remove("no_proxy")
        .env_remove("NO_PROXY")
        .env("http_proxy", "http://127.0.0.1:9")
        .envs(settings.iter().copied())
        .output()
        .unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    String::from_utf8(ran.stdout).unwrap().replace("\r\n", "\n")
}

/// What the script printed with ana's grant, then after she revoked it.
fn the_script(dir: &Path, data: &Path, server: Running) -> (String, String) {
    let ana = serve_support::seed_actor(data, "ana", "editor");
    let grant = json!({
        "label": "Nightly script",
        "actions": [{ "action": "pin_card", "mode": "allow" }, { "action": "tag_card", "mode": "confirm" }],
        "expires_in_secs": 3600,
    });
    let (status, _, made) = serve_support::request(server.1, "POST", "/__delegations", &grant.to_string(), &ana).unwrap();
    assert_eq!(status, 201, "{made}");
    let url = format!("http://127.0.0.1:{}", server.1);
    let settings = [("APP_URL", url.as_str()), ("GRANT", made["token"].as_str().unwrap())];
    let granted = python(dir, SCRIPT, &settings);
    let (status, _, _) = serve_support::request(server.1, "DELETE", &format!("/__delegations/{}", made["id"].as_str().unwrap()), "", &ana).unwrap();
    assert_eq!(status, 204);
    (granted, python(dir, SCRIPT, &settings))
}

#[test]
fn a_script_with_a_grant_calls_only_what_it_allows_on_both_servers() {
    let app = app();
    let dir = app.path();
    let (serve_data, built_data) = (dir.join("serve-state"), dir.join("built-state"));
    std::fs::create_dir_all(&serve_data).unwrap();
    std::fs::create_dir_all(&built_data).unwrap();
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    let served = the_script(dir, &serve_data, start(&mut serve, &serve_data));

    let lines: Vec<&str> = served.0.lines().collect();
    assert_eq!(lines.len(), 5, "{lines:#?}");
    assert_eq!(lines[0], "Ok(value=7)");
    assert_eq!(lines[1], "Err(error='no such card')");
    assert!(lines[2].starts_with("HTTP 403: confirmation_required: "), "{lines:#?}");
    assert!(lines[3].starts_with("HTTP 403: not_granted: "), "{lines:#?}");
    assert_eq!(lines[4], "3", "a route anyone may call");
    let after: Vec<&str> = served.1.lines().collect();
    assert!(after[..4].iter().all(|line| line.starts_with("HTTP 401")), "a revoked grant allows nothing: {after:#?}");
    assert_eq!(after[4], "3");

    let built = the_script(dir, &built_data, start(&mut serve_support::built_server(dir), &built_data));
    assert_eq!(served, built, "`corvid serve` first, the built server second");
}

#[test]
fn a_grants_token_goes_to_actions_only_and_never_where_others_can_read_it() {
    python(app().path(), SENT, &[]);
}
