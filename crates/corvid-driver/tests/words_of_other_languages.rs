//! A line written as another language writes it is told how Corvid writes
//! it, once, and every line Corvid is said to write compiles.

use corvid_driver::compile_to_ir_with_config_at_path;
use corvid_resolve::expected_words::EXPECTED_WORDS;

/// Each form a message gives, used in one program.
const AS_CORVID_WRITES_IT: &str = r#"# a comment starts with #
import "std:time" use time_now
import "std:secrets" use secret

public type Point:
    x: Int
    seen: Option<String>
    tags: List<String>

choice Color:
    Red
    Blue

calc limit() -> Int:
    return 10

calc add(a: Int, b: Int) -> Int:
    return a + b

agent read(n: Int) -> Int:
    return n

agent checked(n: Int) -> Result<Int, String>:
    if n > 3:
        return Err("too many")
    return Ok(n)

agent main(maybe: Option<Int>) -> String:
    x = 1
    x += 1
    xs = [1, 2, 3]
    ready = true and not false or false
    chosen = 1 if ready else 2
    x = read(1)
    made = add(1, 2)
    doubled = xs.map(n -> n * 2)
    kept = xs.filter(n -> n > 1)
    part = xs.slice(0, 2)
    cube = 2.pow(3)
    for n in [1, 2]:
        pass
    for i in range(0, xs.length()):
        x += xs[i]
    n = try read(1) else 0
    name = "Ana"
    text = "hi " + name + n.to_string()
    whole = text.parse_int()
    real = text.parse_float()
    absent: Option<Int> = None
    there = Some(1)
    moment = time_now()
    key = secret("API_KEY")
    return match x:
        1 -> "one"
        _ -> "more"
"#;

/// Words, types and marks a message names that are not a line to write.
const NAMED_ONLY: &[&str] = &["print", "main", "corvid trace list", "Result", "Int", "match", "calc", "agent", "async", "await", ";", "#", "connector", "public", "pattern -> value", "x: Int", "return 10", "false", "true", "+", "for", "try"];

fn errors(source: &str) -> Vec<(&'static str, String, Option<String>)> {
    match compile_to_ir_with_config_at_path(source, std::path::Path::new("main.cor"), None) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|error| (error.code, error.message, error.hint)).collect(),
    }
}

/// What `said` puts in backticks.
fn forms(said: &str) -> Vec<&str> {
    said.split('`').skip(1).step_by(2).collect()
}

fn each_form_compiles(said: &str) {
    for form in forms(said) {
        // A type of a declaration's first line, or a whole line.
        assert!(AS_CORVID_WRITES_IT.contains(form) || NAMED_ONLY.contains(&form), "`{form}` is suggested and not shown to compile: {said}");
    }
}

#[test]
fn each_line_corvid_is_said_to_write_compiles() {
    assert_eq!(errors(AS_CORVID_WRITES_IT), []);
    for (_, said) in EXPECTED_WORDS {
        each_form_compiles(said);
    }
}

#[test]
fn a_line_of_another_language_is_told_corvids_once() {
    for (line, wrote) in [
        ("let x = 1", "`let`"),
        ("const x = 1", "`const`"),
        ("raise \"too many\"", "`raise`"),
        ("throw Failure(\"x\")", "`throw`"),
        ("x = await read(1)", "`await`"),
        ("x = true ? 1 : 2", "`a ? b : c`"),
        ("x = [n * 2 for n in [1, 2]]", "a `for` inside a list"),
        ("x = [1, 2][0:1]", "`[0:2]`"),
        ("x = read(n=1)", "names for the values of a call"),
        ("x = shown(f\"hi\")", "`f\"...\"`"),
        ("x = 2 ** 3", "`**`"),
        ("x++", "`++`"),
        ("x = true || false", "`||`"),
    ] {
        let found = errors(&format!("agent read(n: Int) -> Int:\n    return n\n\nagent main() -> Int:\n    {line}\n    return 1\n"));
        let told: Vec<_> = found.iter().filter(|(code, ..)| *code == "E0065").collect();
        assert_eq!(told.len(), 1, "{line}: {found:#?}");
        let write = told[0].1.strip_prefix(&format!("Corvid does not write {wrote}: ")).unwrap_or_else(|| panic!("{line}: {found:#?}"));
        each_form_compiles(write);
        let others: Vec<_> = found.iter().filter(|(code, ..)| *code != "E0065").collect();
        assert!(others.is_empty(), "{line} is told once: {found:#?}");
    }
}

#[test]
fn a_block_or_a_declaration_of_another_language_is_told_corvids_first() {
    for (source, wrote) in [
        ("class Point:\n    x: Int\n", "`class`"),
        ("struct Point:\n    x: Int\n", "`struct`"),
        ("enum Color:\n    Red\n", "`enum`"),
        ("async agent f() -> Int:\n    return 1\n", "`async`"),
        ("from \"./kinds\" import Point\n", "`from`"),
        ("const LIMIT = 10\n", "`const`"),
        ("// a comment\n", "`//`"),
        ("type P:\n    seen: String?\n", "`String?`"),
        ("type P:\n    tags: String[]\n", "`String[]`"),
        ("agent f(n: Int = 3) -> Int:\n    return n\n", "a value for a parameter to have when none is given"),
        ("agent f() -> Int:\n    try:\n        x = 1\n    return 1\n", "a block under `try:`"),
        ("agent f() -> Int:\n    for (n in [1]):\n        pass\n    return 1\n", "brackets around what a `for` goes through"),
        ("agent f() -> Int:\n    for i, n in [1]:\n        pass\n    return 1\n", "two names in a `for`"),
        ("agent f(x: Int) -> Int:\n    match x:\n        case 1:\n            return 1\n    return 2\n", "`case`"),
    ] {
        let found = errors(&format!("{source}\nagent main() -> Int:\n    return 1\n"));
        let (code, message, _) = &found[0];
        let write = message.strip_prefix(&format!("Corvid does not write {wrote}: ")).filter(|_| *code == "E0065").unwrap_or_else(|| panic!("{source}: {found:#?}"));
        if wrote != "`from`" {
            each_form_compiles(write);
        }
    }
}

#[test]
fn a_mark_or_a_name_of_another_language_is_told_corvids() {
    for (line, hint) in [
        ("x = 1;", "a line ends where it ends, so take the `;` out"),
        ("x = true && false", "write `and` between two conditions"),
        ("x = !true", "write `not` before a condition"),
        ("x = len([1])", "how many a list or a text holds is `xs.length()`"),
        ("x = null", "a value that is absent is `None`, and one that is there is `Some(1)`"),
        ("x = True", "it is written `true`"),
        ("console.log(\"hi\")", "a program shows what its `main` returns; there is no `print`. `corvid trace list` names the record of each run, with the steps it took"),
    ] {
        let found = errors(&format!("agent main() -> Int:\n    {line}\n    return 1\n"));
        assert_eq!(found.iter().filter(|(_, _, said)| said.as_deref() == Some(hint)).count(), 1, "{line}: {found:#?}");
    }
}

/// None of these words is kept by the language: a program may use each as
/// a name of its own.
#[test]
fn each_word_is_still_a_name() {
    let names = ["let", "const", "var", "val", "auto", "raise", "throw", "await", "switch", "case", "class", "struct", "enum", "record", "print", "len", "str", "now", "env", "this"];
    let lines: String = names.iter().map(|name| format!("    {name} = 1\n    total += {name}\n")).collect();
    assert_eq!(errors(&format!("agent main() -> Int:\n    total = 0\n{lines}    return total\n")), []);
}

/// A word that begins a statement or an arm elsewhere is read as a name
/// wherever Corvid reads one: updated, indexed, in an operation, and bound
/// by an arm with a guard.
#[test]
fn a_word_that_begins_a_line_is_still_read_as_a_name() {
    for name in ["switch", "case", "default", "let", "raise", "await"] {
        let source = format!(
            r#"agent main() -> Int:
    {name} = 1
    {name} += 1
    {name} + 1
    {name}
    return {name}

agent listed() -> Int:
    {name} = [1]
    {name}[0] = 2
    return {name}[0]

agent arms(n: Int) -> Int:
    return match n:
        {name} if {name} > 1 -> {name}
        {name} -> 0
"#
        );
        assert_eq!(errors(&source), [], "{name}");
    }
}
