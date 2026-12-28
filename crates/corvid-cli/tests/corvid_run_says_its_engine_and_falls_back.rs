//! `corvid run` checks a program before it builds it and runs on the
//! interpreter what native code cannot run yet. When that check passes a
//! program and code generation then cannot build it, plain `corvid run`
//! used to stop with `native codegen failed`, though the program is
//! correct and the interpreter runs it. Now it runs the program on the
//! interpreter and says so in one line that asks for a report;
//! `--target native` still refuses. `--show-engine` says which engine ran,
//! and `corvid check --native` lists what native code cannot run
//! (readiness 651).

use std::path::Path;
use std::process::{Command, Output};

/// A program the check before a build passes and code generation refuses:
/// a text matched inside `Some(...)` on an `Option` of a grounded value.
/// The stand-in model answers the prompt, so it runs with no key.
/// If this test fails because native code now builds it, or because the
/// check now refuses it, the two agree on it: put another program they
/// disagree on here, or, when there is none, remove the cases that need
/// one. `run_engine`'s own tests hold the words without a program.
const THE_CHECK_PASSES_AND_CODE_GENERATION_REFUSES: &str = r#"effect cited:
    data: grounded

prompt summarize() -> String uses cited:
    "Summarize the report"

agent main() -> Int:
    summary = summarize()
    kept = Some(summary)
    return match kept:
        Some("short") -> 1
        Some(other) -> 2
        None -> 3
"#;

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

const REFUSAL: &str = "this pattern requires the interpreter (line 11)";
const REPORT: &str = "`corvid check --native` did not list this, which is a bug in Corvid and not in your program; please report it at https://github.com/Micrurus-Ai/Corvid-lang/issues";

#[test]
fn a_program_code_generation_refuses_late_runs_on_the_interpreter_and_says_so() {
    let dir = project(THE_CHECK_PASSES_AND_CODE_GENERATION_REFUSES);
    let interpreted = corvid(dir.path(), &["run", "main.cor", "--target", "interp"]);
    assert_eq!((interpreted.status.code(), printed(&interpreted).as_str()), (Some(0), "1"), "the interpreter runs it: {}", said(&interpreted));

    let plain = corvid(dir.path(), &["run", "main.cor"]);
    assert_eq!((plain.status.code(), printed(&plain).as_str()), (Some(0), "1"), "plain `corvid run` gives the interpreter's answer: {}", said(&plain));
    let line = format!("↻ running via interpreter: native code could not build this program: {REFUSAL}. {REPORT}");
    assert_eq!(said(&plain).lines().filter(|said| said.contains("could not build")).collect::<Vec<_>>(), [line.as_str()], "{}", said(&plain));

    // With the engine asked for, it never says native code ran.
    let shown = corvid(dir.path(), &["run", "main.cor", "--show-engine"]);
    assert_eq!(shown.status.code(), Some(0), "{}", said(&shown));
    assert!(said(&shown).contains(&line) && !said(&shown).contains("running as native code"), "{}", said(&shown));
}

#[test]
fn asked_for_native_code_the_same_program_is_refused_and_nothing_runs() {
    let dir = project(THE_CHECK_PASSES_AND_CODE_GENERATION_REFUSES);
    let native = corvid(dir.path(), &["run", "main.cor", "--target", "native"]);
    assert_eq!((native.status.code(), printed(&native).as_str()), (Some(1), ""), "{}", said(&native));
    let line = format!("error: `--target=native` refused: {REFUSAL}. Run without `--target` to fall back to the interpreter. {REPORT}");
    assert!(said(&native).lines().any(|said| said == line), "{}", said(&native));
    assert!(!said(&native).contains("running via interpreter"), "{}", said(&native));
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
