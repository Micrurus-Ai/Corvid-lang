//! A call given the wrong number of values is underlined where it is
//! written. One given none was underlined at the first line of the file, or
//! at the declaration of what it builds; and when another file declares
//! that, at whatever stood at the same position in this one.

use corvid_driver::compile_to_ir_with_config_at_path;

const KINDS: &str = "# A line long enough that a position in this file is another place in the one that imports it.\npublic type Point:\n    x: Int\n    y: Int\n\npublic type Fail:\n    | Down(reason: String)\n\npublic calc add(a: Int, b: Int) -> Int:\n    return a + b\n\npublic agent greet(name: String) -> String:\n    return name\n";

const MAIN: &str = r#"import "./kinds" use Point, Fail, add, greet
import "./kinds" as kinds

type Own:
    x: Int

choice Mine:
    Full(why: String)
    Empty

calc twice(a: Int) -> Int:
    return a * 2

prompt ask(question: String) -> String:
    """{question}"""

agent helper(a: Int) -> Int:
    return a

"#;

/// The source text each wrong count is underlined at, in a program whose
/// `main` runs `line`.
fn underlined(line: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("kinds.cor"), KINDS).unwrap();
    let source = format!("{MAIN}agent main() -> Int:\n    {line}\n    return 1\n");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &source).unwrap();
    let errors = compile_to_ir_with_config_at_path(&source, &path, None).expect_err(line);
    errors.iter().filter(|error| error.code == "E0201").map(|error| source[error.span.start..error.span.end].to_string()).collect()
}

#[test]
fn a_call_given_nothing_is_underlined_itself() {
    for call in [
        "Point()", "kinds.Point()", "Down()", "kinds.Down()", "Own()", "Full()", "twice()", "add()", "kinds.add()", "ask()", "helper()", "greet()", "kinds.greet()",
    ] {
        assert_eq!(underlined(&format!("made = {call}")), [call]);
    }
}

#[test]
fn a_call_inside_another_is_underlined_and_not_the_one_around_it() {
    assert_eq!(underlined("made = twice(add())"), ["add()"]);
    assert_eq!(underlined("made = add(twice(), 2)"), ["twice()"]);
    assert_eq!(underlined("made = twice(twice(1)) + helper()"), ["helper()"]);
}

#[test]
fn a_call_given_some_is_underlined_at_the_first() {
    for call in ["Point(1)", "kinds.Point(1)", "add(1)", "Own(1, 2)"] {
        assert_eq!(underlined(&format!("made = {call}")), ["1"], "{call}");
    }
}
