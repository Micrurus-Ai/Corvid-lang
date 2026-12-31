//! The browser checker says what `corvid check` says
//! (`docs/proposals/the-playground-for-launch.md`).
//!
//! The playground checks a visitor's program with `corvid-browser`, which
//! runs the same lexer, parser, resolver and type checker as the compiler
//! and stops there. A visitor must not be told a program is fine in the
//! browser and wrong on their computer, or the reverse. These tests give
//! both the same programs and require the same errors.
//!
//! One difference is known and held here by name: the compiler also
//! evaluates constant expressions that call calcs, which needs the
//! interpreter, and the interpreter does not run in a browser yet. Its
//! two diagnostics (`E0269`, `W0213`) are the compiler's alone.

use corvid_browser::{check, Severity};
use corvid_driver::compile_to_ir;

/// The errors the compiler reports, by message, in order.
fn compiler_says(source: &str) -> Vec<String> {
    match compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

/// The errors the browser checker reports, by message, in order.
fn browser_says(source: &str) -> Vec<String> {
    check(source).diagnostics.into_iter().filter(|d| matches!(d.severity, Severity::Error)).map(|d| d.message).collect()
}

/// Programs wrong in the ways a visitor's first edits are wrong.
const BROKEN: &[(&str, &str)] = &[
    ("a name that does not exist", "agent main() -> String:\n    return greeting\n"),
    ("a value of the wrong type", "agent main() -> String:\n    return 42\n"),
    ("the wrong number of arguments", "agent double(n: Int) -> Int:\n    return n * 2\n\nagent main() -> Int:\n    return double(1, 2)\n"),
    ("a field the record does not have", "type Book:\n    title: String\n\nagent main() -> String:\n    book = Book(\"Dune\")\n    return book.author\n"),
    (
        "a match that misses a case",
        "choice Light:\n    Red\n    Green\n\nagent name(light: Light) -> String:\n    return match light:\n        Red -> \"red\"\n\nagent main() -> String:\n    return name(Green)\n",
    ),
    ("a value chosen by a condition with two types", "agent main() -> String:\n    done = true\n    return \"finished\" if done else 0\n"),
    ("a value chosen by a condition without else", "agent main() -> String:\n    done = true\n    return \"finished\" if done\n"),
    // What only follows from a line that does not parse is not said.
    ("a use of a declaration that does not parse", "agent greeting(name: String -> String:\n    return name\n\nagent main() -> String:\n    return greeting(\"Ada\")\n"),
    ("a mistake of its own beside a line that does not parse", "agent main() -> String:\n    return \"finished\" if true\n\nagent other() -> Int:\n    return \"two\"\n"),
    ("a line that does not parse in a file that imports", "import \"std:io\" as io\n\nagent main() -> String:\n    return \"finished\" if true\n"),
    ("text added to a number", "agent main() -> String:\n    return \"total: \" + 3\n"),
    (
        "a prompt answered with the wrong type",
        "prompt summarise(notes: String) -> Int:\n    \"\"\"\n    Count the words in {notes}\n    \"\"\"\n\nagent main() -> String:\n    return summarise(\"a b c\")\n",
    ),
    ("an option of a choice that does not exist", "choice Light:\n    Red\n    Green\n\nagent main() -> Light:\n    return Blue\n"),
];

#[test]
fn both_report_the_same_errors_for_a_broken_program() {
    for (what, source) in BROKEN {
        let (compiler, browser) = (compiler_says(source), browser_says(source));
        assert!(!compiler.is_empty(), "{what}: the compiler accepted it:\n{source}");
        assert_eq!(compiler, browser, "{what}: the browser checker and the compiler disagree about:\n{source}");
    }
}

#[test]
fn both_accept_every_tour_example() {
    for topic in corvid_tour_catalog::TOPICS {
        let browser = browser_says(topic.source);
        assert!(browser.is_empty(), "the browser checker refuses `{}`: {browser:#?}", topic.name);
    }
}

/// The one known difference. The compiler runs a calc on constants while
/// compiling and refuses a call that can never succeed; the browser
/// checker has no interpreter to run it with and says nothing. When the
/// interpreter runs in a browser this test fails, and the difference is
/// to be removed, not this assertion loosened.
#[test]
fn constant_evaluation_is_the_compilers_alone_until_the_interpreter_runs_in_a_browser() {
    let source = "calc share(total: Int, people: Int) -> Int:\n    return total / people\n\nagent main() -> Int:\n    return share(100, 0)\n";
    let compiler = compile_to_ir(source).expect_err("a division by zero in a constant call is refused");
    assert!(compiler.iter().any(|d| d.code == "E0269"), "{compiler:#?}");
    assert!(browser_says(source).is_empty(), "the browser checker now evaluates constants: remove the stated difference");
}
