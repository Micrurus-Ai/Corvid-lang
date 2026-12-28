//! A literal inside `Some(...)` is matched alike on the interpreter and in
//! native code when the value it tests is grounded: a text or a number
//! held in a plain `Option` after a grounded prompt answered it, and a
//! grounded `Option` a prompt answered. Native code used to pass the check
//! before a build and then refuse the first with "this pattern requires the
//! interpreter", and refused the second by name (readiness 728).

use std::path::Path;
use std::process::{Command, Output};

const PROGRAM: &str = r#"effect cited:
    data: grounded

prompt summarize() -> String uses cited:
    "Summarize the report"

prompt count() -> Int uses cited:
    "Count the open tickets"

prompt pick() -> Option<String> uses cited:
    "Pick the shortest title"

agent kept_text() -> String:
    kept = Some(summarize())
    return match kept:
        Some("short") -> "the short one"
        Some(other) -> "another"
        None -> "none"

agent kept_number() -> String:
    kept = Some(count())
    return match kept:
        Some(3) -> "three"
        Some(_) -> "another number"
        None -> "none"

agent picked() -> String:
    return match pick():
        Some("short") -> "picked the short one"
        Some(_) -> "picked another"
        None -> "picked none"

agent main() -> String:
    return kept_text() + "; " + kept_number() + "; " + picked()
"#;

fn corvid(dir: &Path, target: &str, replies: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", "main.cor", "--target", target])
        .current_dir(dir)
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env_remove("GEMINI_API_KEY")
        .env_remove("CORVID_ANSWERS")
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies)
        .output()
        .unwrap()
}

fn answer(output: &Output) -> (Option<i32>, String) {
    (output.status.code(), String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[test]
fn a_literal_inside_some_on_a_grounded_value_is_matched_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    for (replies, expected) in [
        (
            r#"{"summarize": "short", "count": 3, "pick": "short"}"#,
            "the short one; three; picked the short one",
        ),
        (
            r#"{"summarize": "long", "count": 4, "pick": "long"}"#,
            "another; another number; picked another",
        ),
    ] {
        let interpreted = corvid(dir.path(), "interp", replies);
        let native = corvid(dir.path(), "native", replies);
        assert_eq!(
            answer(&interpreted),
            (Some(0), expected.to_string()),
            "the interpreter: {}",
            String::from_utf8_lossy(&interpreted.stderr)
        );
        assert_eq!(
            answer(&native),
            answer(&interpreted),
            "native code: {}",
            String::from_utf8_lossy(&native.stderr)
        );
    }
}

/// What native code still refuses here, a name inside another pattern
/// within `Some(...)` on a grounded `Option`, is refused by name, with the
/// arm and the line to write instead, and the interpreter runs it.
#[test]
fn a_name_inside_another_pattern_within_some_on_a_grounded_option_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.cor"),
        r#"effect cited:
    data: grounded

prompt pick() -> Option<Option<String>> uses cited:
    "Pick a title, if there is one"

agent main() -> String:
    return match pick():
        Some(Some(title)) -> title
        Some(None) -> "no title"
        None -> "nothing"
"#,
    )
    .unwrap();
    let replies = r#"{"pick": "short"}"#;
    let interpreted = corvid(dir.path(), "interp", replies);
    assert_eq!(answer(&interpreted), (Some(0), "short".to_string()), "{}", String::from_utf8_lossy(&interpreted.stderr));
    let native = corvid(dir.path(), "native", replies);
    let said = String::from_utf8_lossy(&native.stderr);
    assert_eq!(native.status.code(), Some(1), "{said}");
    assert!(
        said.contains("a `match` on `Grounded<Option<Option<String>>>` whose `Some(...)` arm names a value inside another pattern, which native code does not take out of a grounded `Option` yet; bind the payload with `Some(name)` and match on it"),
        "{said}"
    );
}
