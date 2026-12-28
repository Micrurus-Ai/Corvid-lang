//! A program whose `main` returns a record declared in another file prints
//! it the same way on the interpreter and as a built program, as does one
//! returning a choice declared there.
//!
//! Native code holds a record from an imported file as the record it is in
//! the merged program, everywhere but at the edge of `main`, which refused
//! it in words naming an internal piece of work. Now the edge reads it as
//! a record declared here, so the same program gives the same line.

use std::path::Path;
use std::process::{Command, Output, Stdio};

const ITEMS: &str = r#"public type Item:
    name: String
    count: Int

public choice Season:
    Summer
    Winter(days: Int)
"#;

fn project(main: &str) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("corvid.toml"), "").unwrap();
    std::fs::create_dir(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src").join("main.cor"), main).unwrap();
    std::fs::write(project.path().join("src").join("items.cor"), ITEMS).unwrap();
    project
}

fn run(project: &Path, target: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(project)
        .args(["run", "src/main.cor", "--target", target])
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
        .env_remove("CORVID_MODEL")
        .env_remove("CORVID_ANSWERS")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn an_imported_record_returned_from_main_prints_alike_on_both_engines() {
    for (returns, value, printed) in [
        ("items.Item", r#"items.Item("pen", 3)"#, r#"{"count":3,"name":"pen"}"#),
        ("List<items.Item>", r#"[items.Item("pen", 3), items.Item("cup", 1)]"#, r#"[{"count":3,"name":"pen"},{"count":1,"name":"cup"}]"#),
        ("Option<items.Item>", r#"Some(items.Item("cup", 1))"#, r#"{"count":1,"name":"cup"}"#),
        ("items.Season", "items.Winter(3)", r#"{"fields":[3],"tag":"variant","type":"Season","variant":"Winter"}"#),
    ] {
        let main = format!("import \"./items\" as items\n\nagent main() -> {returns}:\n    return {value}\n");
        let project = project(&main);
        for target in ["interpreter", "native"] {
            let output = run(project.path(), target);
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success(), "{returns} on {target}: {}{}", stdout, String::from_utf8_lossy(&output.stderr));
            assert_eq!(stdout.trim(), printed, "{returns} on {target}");
        }
    }
}
