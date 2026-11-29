//! Compiler questions for coding AIs, CQ-1: `corvid mcp serve` answers
//! `check`, `explain` and `actions` over MCP stdio, read-only.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::{json, Value};

const BOARD: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours

type MoveCard:
    card: Int
    position: Int where between(0, 500)

action move_card(move: MoveCard, by: Caller) -> Int requires permission("board.edit"):
    assistants: allow "Move a card to another column."
    return move.position
"#;

const BROKEN: &str = "agent main() -> Int:\n    return \"text\"\n";

/// Runs one MCP session: each request on its own line, every reply read.
fn session(project: &std::path::Path, requests: &[Value]) -> Vec<Value> {
    let mut child = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")))
        .args(["mcp", "serve"])
        .arg(project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        for request in requests {
            writeln!(stdin, "{request}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

fn call(id: u64, tool: &str, arguments: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": tool, "arguments": arguments}})
}

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src").join("main.cor"), source).unwrap();
    dir
}

#[test]
fn a_session_initializes_lists_the_tools_and_answers_each() {
    let dir = project(BOARD);
    let replies = session(
        dir.path(),
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            call(3, "check", json!({})),
            call(4, "actions", json!({})),
            call(5, "explain", json!({"code": "e0208"})),
            call(6, "callers_of", json!({"name": "move_card"})),
        ],
    );
    // The notification gets no reply.
    assert_eq!(replies.len(), 6, "{replies:#?}");
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "corvid");
    let tools: Vec<&str> = replies[1]["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(tools, ["check", "explain", "callers_of", "impact_of_change", "effects_of", "actions"]);

    let check = &replies[2]["result"]["structuredContent"];
    assert_eq!(check["compiles"], true, "{check}");
    assert_eq!(check["diagnostics"], json!([]));

    let actions = &replies[3]["result"]["structuredContent"]["actions"];
    let text = actions.to_string();
    assert!(text.contains("move_card"), "{actions}");
    assert!(text.contains("board.edit"), "{actions}");

    let explain = &replies[4]["result"]["structuredContent"];
    assert_eq!(explain["code"], "E0208", "{explain}");
    assert!(explain["meaning"].as_str().is_some_and(|m| !m.is_empty()), "{explain}");
}

#[test]
fn check_reports_a_type_error_with_its_code_and_position() {
    let dir = project(BROKEN);
    let replies = session(dir.path(), &[call(1, "check", json!({}))]);
    let check = &replies[0]["result"]["structuredContent"];
    assert_eq!(check["compiles"], false, "{check}");
    let first = &check["diagnostics"][0];
    assert!(first["code"].as_str().is_some_and(|c| c.starts_with('E')), "{first}");
    assert_eq!(first["line"], 2, "{first}");
    assert_eq!(first["severity"], "error");
}

#[test]
fn an_unknown_code_or_tool_is_refused_by_name() {
    let dir = project(BOARD);
    let replies = session(dir.path(), &[call(1, "explain", json!({"code": "E9999"})), call(2, "rewrite", json!({}))]);
    assert_eq!(replies[0]["result"]["isError"], true);
    assert!(replies[0]["result"]["structuredContent"]["error"].as_str().unwrap().contains("E9999"));
    assert_eq!(replies[1]["error"]["code"], -32602);
}

#[test]
fn callers_of_names_the_assistant_exposure_of_an_action() {
    let dir = project(BOARD);
    let replies = session(dir.path(), &[call(1, "callers_of", json!({"name": "move_card"}))]);
    let callers = &replies[0]["result"]["structuredContent"]["callers"];
    let uses: Vec<&str> = callers.as_array().unwrap().iter().map(|c| c["use"].as_str().unwrap()).collect();
    assert!(uses.contains(&"assistant_exposure"), "{callers}");
}

/// Runs git in `dir` with a fixed identity, so the test commits nothing
/// in anyone's name and reads no global configuration.
fn git(dir: &std::path::Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=Corvid test", "-c", "user.email=test@corvid.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// The working tree's change is compared with the last commit: the
/// changed action is named with its assistant exposure.
#[test]
fn impact_of_change_compares_the_working_tree_with_the_last_commit() {
    let dir = project(BOARD);
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "board"]);
    let changed = BOARD.replace("between(0, 500)", "between(0, 100)").replace(
        "action move_card(move: MoveCard, by: Caller)",
        "action move_card(move: MoveCard, note: String, by: Caller)",
    );
    std::fs::write(dir.path().join("src").join("main.cor"), changed).unwrap();

    let replies = session(dir.path(), &[call(1, "impact_of_change", json!({}))]);
    let answer = &replies[0]["result"]["structuredContent"];
    assert_eq!(replies[0]["result"]["isError"], false, "{answer}");
    let changed: Vec<&str> = answer["impact"]["changed"].as_array().unwrap().iter().map(|c| c["declaration"].as_str().unwrap()).collect();
    assert!(changed.contains(&"action move_card") && changed.contains(&"type MoveCard"), "{answer}");
    let action = answer["impact"]["changed"].as_array().unwrap().iter().find(|c| c["declaration"] == "action move_card").unwrap();
    assert!(action["callers"].as_array().unwrap().iter().any(|c| c["use"] == "assistant_exposure"), "{answer}");
}

#[test]
fn impact_of_change_outside_a_repository_says_so() {
    let dir = project(BOARD);
    let replies = session(dir.path(), &[call(1, "impact_of_change", json!({}))]);
    assert_eq!(replies[0]["result"]["isError"], true);
    let answer = replies[0]["result"]["structuredContent"]["error"].as_str().unwrap().to_string();
    assert!(answer.contains("git repository") || answer.contains("no commit"), "{answer}");
}

const REFUNDS: &str = r#"type Receipt:
    id: String

effect refund_call:
    cost: $0.05

tool issue_refund(id: String) -> Receipt dangerous uses refund_call

prompt reason(id: String) -> String uses refund_call:
    "Why refund {id}?"

@budget($0.50)
agent refund(id: String) -> Receipt:
    why = reason(id)
    approve IssueRefund(id)
    return issue_refund(id)
"#;

/// An agent's effects, its approval and the dangerous tool it guards,
/// and its worst-case cost: the numbers `@budget` checks.
#[test]
fn effects_of_names_the_approval_the_dangerous_call_and_the_worst_case_cost() {
    let dir = project(REFUNDS);
    let replies = session(dir.path(), &[call(1, "effects_of", json!({"name": "refund"}))]);
    let answer = &replies[0]["result"]["structuredContent"];
    assert_eq!(replies[0]["result"]["isError"], false, "{answer}");
    assert_eq!(answer["kind"], "agent", "{answer}");
    assert!(answer["effects"].as_array().unwrap().iter().any(|e| e == "refund_call"), "{answer}");
    let approval = &answer["approvals"][0];
    assert_eq!(approval["label"], "IssueRefund", "{answer}");
    assert_eq!(approval["guards"], "issue_refund", "{answer}");
    assert_eq!(answer["dangerous_calls"][0]["name"], "issue_refund", "{answer}");
    // Two calls at $0.05 each.
    let cost = answer["worst_case"]["cost"].as_f64().unwrap();
    assert!((cost - 0.10).abs() < 1e-9, "{answer}");
    assert_eq!(answer["unbounded"], false);
    assert_eq!(answer["budget"], "@budget($0.50)", "{answer}");
}

#[test]
fn effects_of_an_unknown_name_is_refused() {
    let dir = project(REFUNDS);
    let replies = session(dir.path(), &[call(1, "effects_of", json!({"name": "refnd"}))]);
    assert_eq!(replies[0]["result"]["isError"], true);
    assert!(replies[0]["result"]["structuredContent"]["error"].as_str().unwrap().contains("refnd"));
}
