//! An effect that cannot be undone says who may perform it
//! (docs/proposals/an-irreversible-effect-says-who-decides.md): `corvid
//! check` and `corvid build` run the one checker, so both warn (W0104) about
//! `reversible: false` with no `trust:`, both keep compiling it, as before,
//! and neither warns once the effect says who decides.

use std::path::Path;
use std::process::Command;

fn corvid() -> Command {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
}

fn program(dimensions: &str) -> String {
    format!(
        "effect send_receipt:\n    reversible: false\n{dimensions}\ncalc receipt_for(order: String) -> String:\n    return \"receipt for \" + order\n\nagent main() -> String:\n    return receipt_for(\"A-1\")\n"
    )
}

fn said(command: &mut Command, dir: &Path) -> (bool, String) {
    let out = command.current_dir(dir).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn project(main: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), main).unwrap();
    dir
}

#[test]
fn check_and_build_both_warn_about_an_irreversible_effect_that_does_not_say_who_decides() {
    let dir = project(&program(""));
    for command in ["check", "build"] {
        let (ok, text) = said(corvid().arg(command).arg("main.cor"), dir.path());
        assert!(ok, "corvid {command} still compiles it: {text}");
        assert_eq!(text.matches("W0104").count(), 1, "corvid {command}: {text}");
        assert!(text.contains("the effect `send_receipt` cannot be undone"), "corvid {command}: {text}");
    }
}

#[test]
fn neither_warns_once_the_effect_says_who_decides() {
    let dir = project(&program("    trust: autonomous\n"));
    for command in ["check", "build"] {
        let (ok, text) = said(corvid().arg(command).arg("main.cor"), dir.path());
        assert!(ok, "corvid {command}: {text}");
        assert!(!text.contains("W0104"), "corvid {command}: {text}");
    }
}
