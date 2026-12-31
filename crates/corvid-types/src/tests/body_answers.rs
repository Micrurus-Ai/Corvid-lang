//! A body that says it returns a value returns one
//! (`checker/body_answers.rs`). Each program here compiled before, and a
//! call of it was handed nothing.

use super::check;

/// The codes and messages this rule gives `src`, errors then warnings.
fn said(src: &str) -> Vec<String> {
    let checked = check(src);
    let errors = checked.errors.iter().map(|e| (e.kind.code(), e.kind.message()));
    let warnings = checked.warnings.iter().map(|w| (w.kind.code(), w.kind.message()));
    errors.chain(warnings).filter(|(code, _)| matches!(*code, "E0276" | "W0217")).map(|(code, message)| format!("{code} {message}")).collect()
}

const NEVER: &str = "E0276 this ends without returning the `String` it says it returns";
const MAY_NOT: &str = "W0217 a path through this body ends here without returning the `String` it says it returns, and a call that takes it stops the program";

#[test]
fn a_body_with_no_return_is_refused() {
    for body in [
        "match id:\n        1 -> \"one\"\n        _ -> \"other\"",
        "\"one\"",
        "name = \"one\"",
        "for n in [id]:\n        name = \"one\"",
        "pass",
    ] {
        for kind in ["agent", "calc"] {
            let src = format!("{kind} name_of(id: Int) -> String:\n    {body}\n");
            assert_eq!(said(&src), [NEVER], "{src}");
        }
    }
}

#[test]
fn the_help_says_to_return_a_last_line_that_is_a_value() {
    let help = |src: &str| check(src).errors[0].kind.hint().expect("a help");
    assert!(help("agent one() -> String:\n    \"one\"\n").starts_with("write `return` before it"));
    assert!(help("agent one() -> String:\n    pass\n").starts_with("end it with `return` and a `String`"));
}

#[test]
fn a_body_that_returns_on_some_paths_is_warned_about() {
    for body in [
        "if id == 1:\n        return \"one\"",
        "if id == 1:\n        return \"one\"\n    elif id == 2:\n        return \"two\"",
        "for n in [id]:\n        return \"one\"",
        "while true:\n        if id == 1:\n            break\n        return \"one\"",
    ] {
        let src = format!("agent name_of(id: Int) -> String:\n    {body}\n");
        assert_eq!(said(&src), [MAY_NOT], "{src}");
    }
    assert!(crate::STOPS_COMPILING.contains(&"W0217"));
}

/// `?` returns from the body too, so one that is only ever left through it
/// can be correct: it is warned about, not refused.
#[test]
fn a_body_left_through_a_question_mark_is_not_refused() {
    for (answer, src) in [
        ("Option<Int>", "agent absent() -> Option<Int>:
    value: Option<Int> = None
    held = value?
"),
        ("Result<Int, String>", "agent failed(given: Result<Int, String>) -> Result<Int, String>:
    held = given?
"),
    ] {
        assert_eq!(said(src), [MAY_NOT.replace("`String`", &format!("`{answer}`"))], "{src}");
    }
}

#[test]
fn a_body_that_answers_on_every_path_is_accepted() {
    for body in [
        "return \"one\"",
        "return match id:\n        1 -> \"one\"\n        _ -> \"other\"",
        "if id == 1:\n        return \"one\"\n    else:\n        return \"other\"",
        "while true:\n        if id == 1:\n            return \"one\"",
    ] {
        let src = format!("agent name_of(id: Int) -> String:\n    {body}\n");
        assert_eq!(said(&src), [""; 0], "{src}");
    }
    for src in [
        "agent log(id: Int) -> Nothing:\n    seen = id\n",
        "agent count() -> Stream<Int>:\n    yield 1\n    yield 2\n",
    ] {
        assert_eq!(said(src), [""; 0], "{src}");
    }
}
