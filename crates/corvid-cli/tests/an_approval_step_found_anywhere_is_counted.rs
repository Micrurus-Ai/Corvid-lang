//! An approval step is counted wherever the request reaches it (readiness
//! 383, `docs/proposals/an-untrusted-mcp-call-is-an-approval-step.md`):
//!
//! - an `approve` written in an imported module is a step of the action
//!   that calls into it, as one written in the action's own file is: an
//!   action with no `@approval` that reaches one is refused, by
//!   `corvid check` and by `corvid build` alike, since both run the one
//!   checker;
//! - a call to an MCP server named when the program runs may reach a
//!   server corvid.toml does not trust, so it counts as a call that asks:
//!   an action with no `@approval` is warned (W0103) with every untrusted
//!   server it may reach, and one with `@approval` and no other step is
//!   accepted.

use std::path::Path;
use std::process::Command;

fn corvid() -> Command {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
}

const IDENTITY: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        reviewer: "approvals.decide"
"#;

const POLICY: &str = r#"@approval(role: "reviewer", risk: "refund", data: "order", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)"#;

const REVIEW: &str = "public agent sign_off(id: String) -> String:\n    approve Refund(id)\n    return id\n";

fn project(main: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), main).unwrap();
    std::fs::write(dir.path().join("review.cor"), REVIEW).unwrap();
    std::fs::write(
        dir.path().join("corvid.toml"),
        "[mcp.servers.search]\ncommand = [\"search-server\"]\n\n[mcp.servers.notes]\ncommand = [\"notes-server\"]\ntrust = \"autonomous\"\n",
    )
    .unwrap();
    dir
}

fn said(command: &mut Command, dir: &Path) -> (bool, String) {
    let out = command.current_dir(dir).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn refund_program(policy: &str) -> String {
    format!(
        "import \"./review\" as review\n\n{IDENTITY}\n{policy}\naction refund(id: String) -> String requires permission(\"board.edit\"):\n    return review.sign_off(id)\n"
    )
}

#[test]
fn an_imported_approve_needs_an_approval_policy_on_check_and_on_build_alike() {
    let dir = project(&refund_program(""));
    let (checked, check_said) = said(corvid().arg("check").arg("main.cor"), dir.path());
    assert!(!checked, "corvid check refuses it: {check_said}");
    assert!(check_said.contains("E0108") && check_said.contains("action `refund` can reach an `approve`"), "{check_said}");
    let (built, build_said) = said(corvid().arg("build").arg("main.cor"), dir.path());
    assert!(!built, "corvid build refuses it: {build_said}");
    assert!(build_said.contains("E0108") && build_said.contains("action `refund` can reach an `approve`"), "{build_said}");
}

#[test]
fn an_imported_approve_is_the_step_an_approval_policy_is_for() {
    let dir = project(&refund_program(POLICY));
    let (checked, check_said) = said(corvid().arg("check").arg("main.cor"), dir.path());
    assert!(checked, "{check_said}");
    assert!(!check_said.contains("E0108"), "{check_said}");
}

fn picked_program(policy: &str) -> String {
    format!(
        "import \"std:mcp\" use mcp_call\n\n{IDENTITY}\n{policy}\naction look_up(server_name: String) -> String requires permission(\"board.edit\"):\n    return match mcp_call(server_name, \"lookup\", \"{{}}\"):\n        Ok(text) -> text\n        Err(why) -> why\n"
    )
}

#[test]
fn a_server_named_at_run_time_is_warned_without_an_approval_policy_and_accepted_with_one() {
    let dir = project(&picked_program(""));
    let (checked, check_said) = said(corvid().arg("check").arg("main.cor"), dir.path());
    assert!(checked, "it compiles, as it did: {check_said}");
    assert_eq!(check_said.matches("W0103").count(), 1, "{check_said}");
    assert!(
        check_said.contains("action `look_up` calls the tool `lookup` on an MCP server named when it runs, which may be one corvid.toml does not trust (`search`)"),
        "{check_said}"
    );

    let dir = project(&picked_program(POLICY));
    let (checked, check_said) = said(corvid().arg("check").arg("main.cor"), dir.path());
    assert!(checked, "{check_said}");
    assert!(!check_said.contains("E0108") && !check_said.contains("W0103"), "{check_said}");
}
