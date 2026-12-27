//! A scheduled job that runs an agent from an imported module, which asks a
//! person at the terminal, is refused (`E0747`) by `corvid check` and by
//! `corvid build` alike, since both run the one checker.

use std::path::Path;
use std::process::Command;

fn corvid() -> Command {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
}

const COUNTING: &str = "agent count() -> Int:
    return ask(\"How many?\", Int)

public agent nightly() -> Int:
    return count()
";

const MAIN: &str = "import \"./counting\" use nightly

schedule \"0 2 * * *\" zone \"UTC\" -> nightly():
    missed: skip
    retries: 0
";

fn said(command: &mut Command, dir: &Path) -> (bool, String) {
    let out = command.current_dir(dir).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn a_job_running_an_imported_agent_that_asks_is_refused_on_check_and_on_build_alike() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), MAIN).unwrap();
    std::fs::write(dir.path().join("counting.cor"), COUNTING).unwrap();
    let named = "the scheduled job `nightly` asks a person at the terminal (`nightly` → `count` → `ask`)";
    let (checked, check_said) = said(corvid().arg("check").arg("main.cor"), dir.path());
    assert!(!checked, "corvid check refuses it: {check_said}");
    assert!(check_said.contains("E0747") && check_said.contains(named), "{check_said}");
    let (built, build_said) = said(corvid().arg("build").arg("main.cor"), dir.path());
    assert!(!built, "corvid build refuses it: {build_said}");
    assert!(build_said.contains("E0747") && build_said.contains(named), "{build_said}");
}
