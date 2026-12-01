//! Durable action runs DR-1 through a real `corvid serve`: an action that
//! can reach a `with batch` prompt runs as a durable job. The contract marks
//! it `durable`, a plain POST to it is refused with `409
//! respond_async_required`, and the server refuses to start without
//! somewhere durable to keep its runs, a declared retention, or a sign-in
//! for the action to run as.

mod serve_support;

use serde_json::json;
use serve_support::{request, seed_actor, with, CSRF_SECRET};
use std::path::Path;
use std::process::{Child, Command, Output};
use std::time::{Duration, Instant};

const MODEL_AND_PROMPT: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        sorter: "tickets.sort"

model fast:
    provider: openai
    name: "gpt-4o-mini"

prompt classify(text: String) -> String:
    route:
        _ -> fast
    with batch
    "Classify {text}"

prompt greet(name: String) -> String:
    route:
        _ -> fast
    "Greet {name}"

action sort_ticket(text: String) -> String requires permission("tickets.sort"):
    return classify(text)

action say_hello(name: String) -> String requires permission("tickets.sort"):
    return greet(name)

traces: none
"#;

fn program(server: &str) -> String {
    format!("{MODEL_AND_PROMPT}\n{server}")
}

const KEPT: &str = "server app:\n    runs kept: 168 hours\n";

fn serve_command(dir: &Path, data: Option<&Path>, port: u16) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .arg("serve")
        .arg(dir.join("main.cor"))
        .arg("--listen")
        .arg(format!("127.0.0.1:{port}"))
        .env("CORVID_CSRF_SECRET", CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .env_remove("CORVID_SERVE_DATA_DIR")
        .current_dir(dir);
    if let Some(data) = data {
        command.env("CORVID_SERVE_DATA_DIR", data);
    }
    command
}

/// `corvid serve` on `source`, expected to refuse to start: its output.
fn refused_to_start(source: &str, with_data_dir: bool) -> Output {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let output = serve_command(dir.path(), with_data_dir.then_some(data.as_path()), 0).output().unwrap();
    assert!(!output.status.success(), "serve refuses to start");
    output
}

#[test]
fn a_durable_action_needs_a_data_dir_a_retention_and_a_sign_in() {
    let no_data = refused_to_start(&program(KEPT), false);
    let said = String::from_utf8_lossy(&no_data.stderr);
    assert!(said.contains("sort_ticket") && said.contains("CORVID_SERVE_DATA_DIR"), "{said}");

    let no_retention = refused_to_start(&program("server app:\n    route GET \"/health\" -> json Bool:\n        return true\n"), true);
    let said = String::from_utf8_lossy(&no_retention.stderr);
    assert!(said.contains("runs kept: 168 hours") && said.contains("never kept by default"), "{said}");

    let open = program(KEPT).replace("action sort_ticket(text: String) -> String requires permission(\"tickets.sort\"):", "action sort_ticket(text: String) -> String requires anyone:");
    let said = String::from_utf8_lossy(&refused_to_start(&open, true).stderr).to_string();
    assert!(said.contains("sort_ticket") && said.contains("requires no sign-in"), "{said}");
}

#[test]
fn the_contract_marks_only_the_action_that_can_reach_a_batch_prompt() {
    let contract = corvid_driver::compile_to_application_contract_with_config(&program(KEPT), "main.cor", "", None).unwrap_or_else(|d| panic!("{d:#?}"));
    let durable = |name: &str| {
        let action = contract.actions.iter().find(|a| a.callable.name == name).unwrap();
        action.progress.as_ref().map(|progress| progress.durable)
    };
    assert_eq!(durable("sort_ticket"), Some(true));
    assert_eq!(durable("say_hello"), Some(false));
    let json = serde_json::to_value(&contract).unwrap();
    let say_hello = json["actions"].as_array().unwrap().iter().find(|a| a["name"] == "say_hello").unwrap();
    assert!(say_hello["progress"].get("durable").is_none(), "absent unless true: {say_hello}");
}

#[test]
fn a_retention_is_a_fixed_duration() {
    let errors = match corvid_driver::compile_to_ir(&program("server app:\n    runs kept: 7 days\n")) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    };
    assert!(errors.iter().any(|e| e.starts_with("[E0730]") && e.contains("no fixed length")), "{errors:#?}");
}

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_plain_post_to_a_durable_action_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), program(KEPT)).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = seed_actor(&data, "ana", "sorter");
    let port = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    let _served = Served(serve_command(dir.path(), Some(&data), port).stdout(std::process::Stdio::null()).spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(60);
    while request(port, "GET", "/healthz", "", &[]).is_none() {
        assert!(Instant::now() < deadline, "server did not start");
        std::thread::sleep(Duration::from_millis(100));
    }
    let body = json!({ "text": "my order never came" }).to_string();
    let (status, _, reply) = request(port, "POST", "/actions/sort_ticket", &body, &ana).unwrap();
    assert_eq!(status, 409, "{reply}");
    assert_eq!(reply["error"], "respond_async_required", "{reply}");

    // An ordinary action is called as before.
    let (status, _, reply) = request(port, "POST", "/actions/say_hello", &json!({ "name": "Ana" }).to_string(), &with(&ana, ("X-Test", "1"))).unwrap();
    assert_ne!(status, 409, "{reply}");
}
