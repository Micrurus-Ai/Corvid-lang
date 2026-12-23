//! An approval card shows the risk the running action's `@approval`
//! declares, even for an `approve` in a helper the action calls or in one of
//! its parallel arms, and "not declared" outside any such action. The same
//! programs run on the interpreter and as native code, which show the same.

use std::io::Write;
use std::process::{Command, Stdio};

const ONE_ACTION: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reviewer: "approvals.decide"

@approval(role: "reviewer", risk: "ticket change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action close_ticket(id: Int) -> Int requires authenticated:
    return ask(id)

agent ask(id: Int) -> Int:
    approve CloseAsRefunded(id)
    return id

agent main() -> Int:
    closed = close_ticket(123)
    return ask(closed)
"#;

const PARALLEL_ARMS: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reviewer: "approvals.decide"

@approval(role: "reviewer", risk: "bulk close", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action close_many(ids: List<Int>) -> Int requires authenticated:
    closed = parallel for id in ids, at most 2:
        ask(id)
    return closed.length()

agent ask(id: Int) -> Int:
    approve CloseAsRefunded(id)
    return id

agent main() -> Int:
    total = close_many([1, 2])
    return ask(total)
"#;

/// The risks the approval cards show, in order, running `source` on
/// `target` and approving each.
fn risks(source: &str, target: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", "main.cor", "--target", target])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"y\ny\ny\ny\n").unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success(), "{target}: {}", String::from_utf8_lossy(&result.stderr));
    let output = String::from_utf8(result.stdout).unwrap();
    assert!(!output.contains("money-moving"), "{target}: {output}");
    output.lines().filter_map(|line| line.trim().strip_prefix("risk: ").map(str::to_string)).collect()
}

#[test]
fn the_prompt_shows_only_the_active_actions_declared_risk_on_both_tiers() {
    for target in ["interpreter", "native"] {
        assert_eq!(risks(ONE_ACTION, target), ["ticket change", "not declared"], "{target}");
    }
}

#[test]
fn an_approve_in_a_parallel_arm_shows_its_actions_risk_on_both_tiers() {
    for target in ["interpreter", "native"] {
        assert_eq!(risks(PARALLEL_ARMS, target), ["bulk close", "bulk close", "not declared"], "{target}");
    }
}
