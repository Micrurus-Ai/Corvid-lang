use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn the_prompt_shows_only_the_active_actions_declared_risk() {
    let dir = tempfile::tempdir().unwrap();
    let source = r#"identity users:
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
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", "main.cor", "--target", "interpreter"])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"y\ny\n").unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let output = String::from_utf8(result.stdout).unwrap();
    let risks: Vec<_> = output.lines().filter_map(|line| line.trim().strip_prefix("risk: ")).collect();
    assert_eq!(risks, ["ticket change", "not declared"]);
    assert!(!output.contains("money-moving"));
}
