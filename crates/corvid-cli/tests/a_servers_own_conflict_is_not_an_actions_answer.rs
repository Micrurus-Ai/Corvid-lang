//! An action that returns a `Conflict` answers it with `409`, and a server
//! answers its own refusal of a retry with `409` too. The generated Python
//! client returns the first as the action's `Err` and raises the second,
//! with the server's name for it. The TypeScript client is held to the same
//! by `scripts/verify_client_package.py`.

use std::process::Command;

const PROGRAM: &str = r#"type Move:
    card: Int
    to: String

action claim(card: Int) -> Result<Move, Conflict<Move>> requires anyone:
    if card > 2:
        return Err(Taken(Move(card, "Done")))
    return Ok(Move(card, "Doing"))

traces: none
"#;

/// The client against a server of the script's own, which gives each body
/// with status 409.
const SCRIPT: &str = r#"
import json
from http.server import BaseHTTPRequestHandler, HTTPServer
from threading import Thread
from models import CorvidClient, CorvidHTTPError, Err

bodies = []

class Answer(BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length") or 0))
        body = json.dumps(bodies.pop(0)).encode()
        self.send_response(409)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def log_message(self, *args):
        pass

server = HTTPServer(("127.0.0.1", 0), Answer)
Thread(target=server.serve_forever, daemon=True).start()
client = CorvidClient(f"http://127.0.0.1:{server.server_port}")

bodies.append({"tag": "err", "err": {"tag": "variant", "variant": "Taken", "fields": [{"card": 3, "to": "Done"}]}})
answer = client.claim(3)
assert isinstance(answer, Err) and "Done" in repr(answer), answer

for body, code in (
    ({"error": "call_stopped_part_way", "detail": "the first call stopped", "run": "run-7"}, "call_stopped_part_way"),
    ({"error": "retry_in_progress", "detail": "it still runs"}, "retry_in_progress"),
    ("a proxy's words", None),
):
    bodies.append(body)
    try:
        answer = client.claim(3)
    except CorvidHTTPError as error:
        assert (error.status, error.code, error.body) == (409, code, body), (error.status, error.code, error.body)
        assert code is None or code in str(error), error
    else:
        raise AssertionError(f"the server's own refusal came back as the action's answer: {answer}")
"#;

#[test]
fn a_servers_own_conflict_is_raised_by_name_and_an_actions_is_returned() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let made = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["generate", "sdk", "main.cor", "--language", "python", "--out", "sdk"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let ran = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["-c", SCRIPT])
        .current_dir(dir.path().join("sdk"))
        .env("no_proxy", "127.0.0.1")
        .output()
        .unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
}
