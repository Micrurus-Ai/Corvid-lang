//! A program that calls an action through the generated Python client and
//! names the attempt with `retry_key` has it run once, however often it
//! sends the call, on `corvid serve` and on a built server alike. The
//! TypeScript client is held to sending the same header by
//! `scripts/verify_client_package.py`.

mod serve_support;

use std::path::Path;
use std::process::Command;

const PROGRAM: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")

action buy(ticket: String) -> String requires authenticated:
    return "bought " + ticket

traces: none

server shop:
    retries answered for: 24 hours
"#;

const SCRIPT: &str = r#"
import sys
from models import CorvidClient, CorvidHTTPError

port, cookie, csrf = sys.argv[1:]
session = dict(part.strip().split("=", 1) for part in cookie.split(";"))["corvid_session"]
client = CorvidClient(f"http://127.0.0.1:{port}", session=session, csrf=csrf)

# Two keys and two calls without one are four runs, and the retry is none.
for key in ("order-1", "order-1", "order-2", None, None):
    assert client.buy("front row", retry_key=key) == "bought front row"

# A key that is not one is refused, and never dropped on the way.
for ticket, key, code in (("balcony", "order-1", "idempotency_key_reused"), ("front row", "", "invalid_idempotency_key")):
    try:
        answer = client.buy(ticket, retry_key=key)
    except CorvidHTTPError as error:
        assert error.code == code, error
    else:
        raise AssertionError(f"{key!r} was answered {answer!r}")
"#;

fn a_client_retries(dir: &Path, data: &Path, mut server: Command) {
    std::fs::create_dir_all(data).unwrap();
    let person = serve_support::seed_actor_with(data, "ana", None);
    let header = |name: &str| person.iter().find(|(header, _)| header.eq_ignore_ascii_case(name)).map(|(_, value)| value.clone()).unwrap();
    server
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret");
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut server);
    let ran = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["-c", SCRIPT, &port.to_string(), &header("cookie"), &header("x-csrf-token")])
        .current_dir(dir.join("sdk"))
        .env("no_proxy", "127.0.0.1")
        .output();
    let history = serve_support::request(port, "GET", "/__activity", "", &person);
    let _ = child.kill();
    let _ = child.wait();
    let ran = ran.unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    let (_, _, history) = history.expect("the server answers");
    assert_eq!(history["activity"].as_array().map(Vec::len), Some(4), "{history}");
}

#[test]
fn a_call_sent_again_with_its_key_runs_once_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let made = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["generate", "sdk", "main.cor", "--language", "python", "--out", "sdk"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));

    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    a_client_retries(dir.path(), &dir.path().join("serve-state"), serve);
    a_client_retries(dir.path(), &dir.path().join("built-state"), serve_support::built_server(dir.path()));
}
