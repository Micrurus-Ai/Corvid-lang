//! A route that reaches a dangerous tool through an agent in an imported
//! module, with no approval on the way, is named (`E0110`) by `corvid
//! check` and by `corvid build` alike, since both run the one checker.

use std::path::Path;
use std::process::Command;

fn corvid() -> Command {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
}

const REFUNDS: &str = "public type Receipt:
    id: String

public tool issue_refund(id: String) -> Receipt dangerous

public agent refund(id: String) -> Receipt:
    return issue_refund(id)
";

const MAIN: &str = "import \"./refunds\" use refund, Receipt

traces: none

server refund_api:
    route POST \"/refunds/{id}\" -> json Receipt:
        return refund(path.id)
";

fn said(command: &mut Command, dir: &Path) -> (bool, String) {
    let out = command.current_dir(dir).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn a_route_through_an_imported_agent_is_named_on_check_and_on_build_alike() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), MAIN).unwrap();
    std::fs::write(dir.path().join("refunds.cor"), REFUNDS).unwrap();
    let named = "`route POST /refunds/{id} on server `refund_api`` can reach dangerous tool `issue_refund`";
    let (checked, check_said) = said(corvid().arg("check").arg("main.cor"), dir.path());
    assert!(!checked, "corvid check refuses it: {check_said}");
    assert!(check_said.contains("E0110") && check_said.contains(named), "{check_said}");
    let (built, build_said) = said(corvid().arg("build").arg("main.cor"), dir.path());
    assert!(!built, "corvid build refuses it: {build_said}");
    assert!(build_said.contains("E0110") && build_said.contains(named), "{build_said}");
}
