//! `corvid test` never waits on the keyboard. A test that reaches an
//! `approve` and declares no decision used to print nothing and wait for
//! a line on stdin, so a run whose stdin stays open never ended. The
//! command is run here with stdin held open and must still finish.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SOURCE: &str = "tool issue_refund(id: String) -> String dangerous

agent refund(id: String) -> String:
    approve IssueRefund(id)
    return issue_refund(id)

mock issue_refund(id: String) -> String:
    return \"refunded \" + id

test refund_is_paid:
    result = refund(\"o1\")
    assert result == \"refunded o1\"
";

#[test]
fn a_test_with_no_declared_decision_ends_with_what_to_write() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("refunds.cor");
    std::fs::write(&path, SOURCE).unwrap();
    // stdin is a pipe this test holds open and never writes to.
    let mut child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("test")
        .arg(&path)
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _held_open = child.stdin.take();
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > Duration::from_secs(60) {
            child.kill().ok();
            panic!("`corvid test` was still waiting after a minute");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let output = child.wait_with_output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(!status.success(), "the test fails: {text}");
    assert!(text.contains("approve IssueRefund") && text.contains("approvals: approve all"), "{text}");
}
