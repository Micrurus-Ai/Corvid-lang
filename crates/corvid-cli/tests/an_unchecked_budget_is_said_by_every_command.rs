//! `corvid check`, `corvid run` and `corvid build` each say when an
//! agent's `@budget` cannot be checked while compiling (`W0252`), and none
//! of them stops for it. `corvid serve` compiles through the same function
//! as `corvid run`; the driver's `an_unchecked_budget_says_why` holds the
//! reasons and the editor.

use std::process::Command;

const PROGRAM: &str = r#"prompt draft(text: String) -> String:
    "Draft {text}"

@budget($0.05)
agent loose(text: String) -> String:
    return draft(text)

agent main() -> String:
    return "ready"
"#;

#[test]
fn check_run_and_build_each_say_an_unchecked_budget() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.cor"), PROGRAM).unwrap();
    let corvid = env!("CARGO_BIN_EXE_corvid");
    for args in [&["check", "app.cor"][..], &["run", "--target", "interp", "app.cor"], &["build", "app.cor"]] {
        let output = Command::new(corvid).args(args).current_dir(dir.path()).env_remove("CORVID_MODEL").output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "corvid {args:?} does not stop for a warning: {stderr}");
        assert!(
            stderr.contains("[W0252]") && stderr.contains("the $0.05 budget of agent `loose` is not checked while compiling") && stderr.contains("still held while the program runs"),
            "corvid {args:?}: {stderr}"
        );
        if args[0] == "run" {
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "ready");
        }
    }
}
