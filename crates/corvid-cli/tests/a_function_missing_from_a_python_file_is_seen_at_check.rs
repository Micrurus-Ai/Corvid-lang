//! `corvid check` warns about a function that is nowhere in the project's
//! own Python file it is imported from, and names the one that was meant.
//! It was first seen when the call ran and Python stopped it. The file is
//! read and never run, so the check needs no Python.

use std::process::Command;

const PYTHON: &str = r#"from statistics import mean as average

double = lambda n: n * 2


def forecast(days):
    return days * 3
"#;

/// What `corvid check` says of a program that imports `functions` from
/// `python/sales.py`, which holds `python`; and that it passes.
fn checked(functions: &[&str], python: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("python")).unwrap();
    std::fs::write(dir.path().join("python/sales.py"), python).unwrap();
    let imported: String = functions.iter().map(|name| format!("    fn {name}(days: Int) -> Int\n")).collect();
    std::fs::write(dir.path().join("numbers.cor"), format!("import python \"./python/sales\" as sales effects: pure:\n{imported}")).unwrap();
    std::fs::write(
        dir.path().join("main.cor"),
        format!("import \"./numbers\" as numbers\nimport python \"./python/sales\" as sales effects: pure:\n{imported}\nagent main() -> Int:\n    return sales.{}(2)\n", functions[0]),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["check", "main.cor"]).current_dir(dir.path()).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{said}");
    said
}

#[test]
fn a_misspelt_function_is_named_with_the_one_that_was_meant() {
    let said = checked(&["forcast"], PYTHON);
    assert!(said.contains("W0216"), "{said}");
    assert!(said.contains("`python/sales.py` has nothing named `forcast`, so a call to it fails when it runs"), "{said}");

    // The module the program imports has the same mistake, and is told too.
    assert_eq!(said.matches("did you mean `forecast`?").count(), 2, "{said}");
    assert!(said.contains("numbers.cor"), "{said}");
}

#[test]
fn a_function_with_no_near_name_says_what_to_do() {
    let said = checked(&["refund"], PYTHON);
    assert!(said.contains("write the function in that file, or correct the name after `fn`"), "{said}");
}

#[test]
fn a_function_that_is_there_or_may_be_is_not_warned_about() {
    // Defined, assigned and imported.
    let said = checked(&["forecast", "double", "average"], PYTHON);
    assert!(!said.contains("W0216"), "{said}");
    // Python makes the name while it runs.
    let said = checked(&["forcast"], "from shapes import *\n");
    assert!(!said.contains("W0216"), "{said}");
}
