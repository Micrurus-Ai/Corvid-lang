//! A failed comparison in a test shows both sides (market readiness,
//! item 14). `assert a == b` printed only "assertion evaluated to false".

use std::process::Command;

const SOURCE: &str = r#"type Point:
    x: Int
    y: Int

agent total(a: Int, b: Int) -> Int:
    return a + b

agent lookup(name: String) -> Result<String, String>:
    return Err("no entry for " + name)

test numbers_differ:
    assert total(2, 2) == 5

test text_and_records_differ:
    name = "ada"
    assert name == "bob"
    assert Point(1, 2) == Point(1, 3)

test an_ordering_fails:
    assert total(1, 1) > 10

test an_error_is_shown:
    assert lookup("ada") == Ok("found")

test a_comparison_that_holds:
    assert total(2, 3) == 5
    assert total(2, 3) != 6

test not_a_comparison:
    assert false
"#;

#[test]
fn a_failed_comparison_shows_both_sides() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, SOURCE).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(dir.path()).arg("test").arg(&path).output().unwrap();
    let shown = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("1 passed, 5 failed"), "{shown}");
    // Each side on its own line under the assertion.
    for expected in [
        "left:  4\n      right: 5",
        "left:  \"ada\"\n      right: \"bob\"",
        "left:  2\n      right: 10",
        "no entry for ada",
    ] {
        assert!(shown.contains(expected), "expected {expected:?} in:\n{shown}");
    }
    // Each failure quotes its own line, so a test with several
    // assertions says which one failed, directly above that one's sides.
    for (line, sides) in [
        ("Failed: assert name == \"bob\"", "left:  \"ada\""),
        ("Failed: assert Point(1, 2) == Point(1, 3)", "left:  Point"),
        ("Failed: assert total(1, 1) > 10", "left:  2"),
        ("Failed: assert false", ""),
    ] {
        let at = shown.find(line).unwrap_or_else(|| panic!("expected `{line}` in:\n{shown}"));
        let next = shown[at..].lines().nth(1).unwrap_or("");
        assert!(next.contains(sides), "under `{line}` expected `{sides}`, got `{next}` in:\n{shown}");
    }
    assert!(!shown.contains("assert <expr>"), "no assertion is named by its kind alone:\n{shown}");
    // The two records are both shown, with the field that differs.
    let records: Vec<&str> = shown.lines().filter(|line| line.contains("Point")).collect();
    assert!(records.iter().any(|line| line.contains("left:") && line.contains('2')), "{shown}");
    assert!(records.iter().any(|line| line.contains("right:") && line.contains('3')), "{shown}");
    // An assertion that is not a comparison has no sides to show.
    assert_eq!(shown.matches("left:").count(), 5, "{shown}");
}

/// Two sides that differ only in a character nobody can see look the same
/// when they are printed. Money written for a locale has a no-break space,
/// and a test that expects a plain one failed with two equal lines.
#[test]
fn two_sides_that_look_the_same_show_what_differs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, "test money:\n    price: Decimal = 12.50\n    said = price.format_currency(\"EUR\", \"de-DE\")\n    assert said == \"12,50 €\"\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(dir.path()).arg("test").arg(&path).output().unwrap();
    let shown = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("left:  \"12,50\\u{a0}€\"\n      right: \"12,50 €\"\n      The two look the same."), "{shown}");
}

/// An assertion that stops with an error says what went wrong and not
/// where in bytes. It used to begin "[2321..2366] prompt `triage` has no
/// recorded answer": two offsets a reader cannot turn into a place.
#[test]
fn an_assertion_that_errors_is_reported_without_byte_positions() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.cor"),
        "agent half(n: Int) -> Int:\n    return 10 / n\n\ntest a_division_by_zero:\n    assert half(0) == 5\n\ntest setup_that_fails:\n    part = half(0)\n    assert part == 5\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["test", "main.cor"]).current_dir(dir.path()).output().unwrap();
    let shown = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success(), "{shown}");
    assert!(shown.contains("division by zero"), "{shown}");
    // No `[12..34]` anywhere in the report.
    let positions = shown
        .match_indices('[')
        .filter(|(at, _)| {
            let rest = &shown[at + 1..];
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            digits > 0 && rest[digits..].starts_with("..")
        })
        .count();
    assert_eq!(positions, 0, "{shown}");
}
