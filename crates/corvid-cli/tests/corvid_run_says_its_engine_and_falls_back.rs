//! `corvid run` checks a program before it builds it and runs on the
//! interpreter what native code cannot run yet. When that check passes a
//! program and code generation then cannot build it, plain `corvid run`
//! used to stop with `native codegen failed`, though the program is
//! correct and the interpreter runs it. Now it runs the program on the
//! interpreter and says so in one line that asks for a report;
//! `--target native` still refuses. `--show-engine` says which engine ran,
//! and `corvid check --native` lists what native code cannot run
//! (readiness 651).
//!
//! No program is known on which the check and code generation disagree
//! any more (the last, a text matched inside `Some(...)` on a grounded
//! value, builds since readiness 728), so the fallback's words are held by
//! `run_engine`'s own tests, without a program.

use std::path::Path;
use std::process::{Command, Output};

const RUNS_AS_NATIVE_CODE: &str = "agent main() -> Int:\n    return 6 * 7\n";

const USES_TWO_THINGS_NATIVE_CODE_CANNOT_RUN: &str = r#"tool lookup(id: String) -> Int

agent main(id: String) -> Int:
    weights = {"k": [1.5]}
    return lookup(id)
"#;

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        // No provider's key, and the stand-in model answers every prompt.
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env_remove("GEMINI_API_KEY")
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "short")
        .output()
        .unwrap()
}

fn project(program: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), program).unwrap();
    dir
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn printed(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[test]
fn show_engine_says_which_engine_runs_the_program_and_nothing_is_said_without_it() {
    let dir = project(RUNS_AS_NATIVE_CODE);
    let native = corvid(dir.path(), &["run", "main.cor", "--show-engine"]);
    assert_eq!((native.status.code(), printed(&native).as_str()), (Some(0), "42"), "{}", said(&native));
    assert!(said(&native).lines().any(|said| said == "↻ running as native code"), "{}", said(&native));

    let interpreted = corvid(dir.path(), &["run", "main.cor", "--target", "interp", "--show-engine"]);
    assert_eq!((interpreted.status.code(), printed(&interpreted).as_str()), (Some(0), "42"), "{}", said(&interpreted));
    assert!(
        said(&interpreted).lines().any(|said| said == "↻ running via interpreter: asked for with `--target interpreter` or `[run] target` in corvid.toml"),
        "{}",
        said(&interpreted)
    );

    for quiet in [corvid(dir.path(), &["run", "main.cor"]), corvid(dir.path(), &["run", "main.cor", "--target", "interp"])] {
        assert_eq!(printed(&quiet), "42");
        assert!(!said(&quiet).contains("running as") && !said(&quiet).contains("running via"), "{}", said(&quiet));
    }
}

#[test]
fn check_native_lists_what_native_code_cannot_run_and_plain_check_does_not() {
    let dir = project(USES_TWO_THINGS_NATIVE_CODE_CANNOT_RUN);
    let listed = corvid(dir.path(), &["check", "main.cor", "--native"]);
    assert_eq!(listed.status.code(), Some(0), "a program native code cannot run is still a correct program: {}", said(&listed));
    let lines: Vec<String> = printed(&listed).lines().map(str::to_owned).collect();
    assert_eq!(lines[1], "native code cannot run this program yet; `corvid run` runs it on the interpreter. What it cannot run:", "{lines:#?}");
    assert!(lines[2].starts_with("  - a `Map<String, List<Float>>` has `List<Float>` values") && lines[2].ends_with("(in `main`, line 4)"), "{lines:#?}");
    assert!(lines[3].starts_with("  - program calls tool `lookup`") && lines[3].ends_with("(in `main`, line 5)"), "{lines:#?}");
    assert_eq!(lines.len(), 4, "{lines:#?}");

    let plain = corvid(dir.path(), &["check", "main.cor"]);
    assert_eq!(printed(&plain).lines().count(), 1, "plain `corvid check` says what it said before: {}", printed(&plain));

    let dir = project(RUNS_AS_NATIVE_CODE);
    let nothing = corvid(dir.path(), &["check", "main.cor", "--native"]);
    assert_eq!(printed(&nothing).lines().last(), Some("native code: nothing found in this program that it cannot run"), "{}", printed(&nothing));
}

/// A program that imports Python builds once `corvid.toml` says which
/// Python it uses, which the check says and the build used to say last.
#[test]
fn check_native_says_that_the_python_line_is_missing() {
    let dir = project("import python \"math\" as math effects: pure:
    fn sqrt(x: Float) -> Float

agent main() -> Float:
    return math.sqrt(4.0)
");
    let missing = corvid(dir.path(), &["check", "main.cor", "--native"]);
    let last = printed(&missing).lines().last().unwrap_or_default().to_string();
    assert!(last.starts_with("native code can run this program once `corvid.toml` says which Python it uses. Python library required") && last.contains("`library = \"found\"`"), "{last}");

    std::fs::write(dir.path().join("corvid.toml"), "[python]
library = \"found\"
").unwrap();
    let declared = corvid(dir.path(), &["check", "main.cor", "--native"]);
    assert_eq!(printed(&declared).lines().last(), Some("native code: nothing found in this program that it cannot run"), "{}", printed(&declared));
}
