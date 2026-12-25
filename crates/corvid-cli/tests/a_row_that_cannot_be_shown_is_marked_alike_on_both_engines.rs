//! `show_each` marks a row that cannot be drawn alike on the interpreter
//! and as a built binary (docs/proposals/one-row-that-cannot-be-shown.md).
//!
//! Each case runs the same program on both engines and compares what each
//! prints, its log and how it ends:
//!
//! - a division by zero two calcs deep in one row, so the stop unwinds out
//!   of the calc that stopped and the calc that called it;
//! - a list read past its end in one row;
//! - the same calc called by itself, outside any row, which still stops
//!   the program, with the line, as it did before `show_each` existed;
//! - the same list drawn with `map`, which still fails whole;
//! - a recursion in one row that nests calls past the limit both engines
//!   share, which is never the row's own fault, so the whole run stops;
//! - a function the item carries as a value, named (and called nowhere by
//!   name) or written as a lambda, that the calc calls and that stops in
//!   one row;
//! - that lambda called outside any row, which still stops the program.

use std::path::Path;
use std::process::{Command, Output, Stdio};

const PROGRAM: &str = r#"import "std:ui" as ui
import "std:ui" use View

calc share(n: Int) -> Int:
    return 100 / n

calc share_row(n: Int) -> View:
    return ui.inline_text(share(n).to_string())

calc pick_row(i: Int) -> View:
    xs = [10, 20]
    return ui.inline_text(xs[i].to_string())

calc deep(n: Int) -> Int:
    if n == 0:
        return 0
    return deep(n - 1) + 1

calc deep_row(n: Int) -> View:
    return ui.inline_text(deep(n).to_string())

calc portion(n: Int) -> Int:
    return 100 / n

type Line:
    n: Int
    shown: (Int) -> Int

calc line_row(line: Line) -> View:
    f = line.shown
    return ui.inline_text(f(line.n).to_string())

agent drawn(rows: List<View>) -> String:
    return ui.page("Rows", [ui.fragment(rows)])

agent main(case: Int) -> String:
    if case == 0:
        return drawn([5, 0, 4].show_each(share_row))
    if case == 1:
        return drawn([0, 5, 1].show_each(pick_row))
    if case == 2:
        return share_row(case - 2).html
    if case == 3:
        return drawn([5, 0, 4].map(share_row))
    if case == 4:
        return drawn([1, 20000, 2].show_each(deep_row))
    if case == 5:
        return drawn([Line(5, portion), Line(0, portion), Line(4, portion)].show_each(line_row))
    split: (Int) -> Int = n -> 100 / n
    if case == 6:
        return drawn([Line(5, split), Line(0, split), Line(4, split)].show_each(line_row))
    return split(case - 7).to_string()
"#;

const NESTED_TOO_DEEP: &str = "calls nested more than 10000 deep, so the run stopped";

const MARK: &str = r#"<span data-corvid-row-not-shown role="note">This row could not be shown.</span>"#;

fn run(source: &Path, target: &str, case: i64) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", "--target", target])
        .arg(source)
        .arg(case.to_string())
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The lines a run wrote to standard error that the program wrote: the
/// row's record or the stop, not a build's progress.
fn said(output: &Output) -> Vec<String> {
    text(&output.stderr).lines().filter(|line| line.starts_with("corvid: ")).map(str::to_string).collect()
}

#[test]
fn a_row_that_cannot_be_shown_is_marked_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("rows.cor");
    std::fs::write(&source, PROGRAM).unwrap();
    for case in 0..8 {
        let interpreted = run(&source, "interpreter", case);
        let built = run(&source, "native", case);
        let both = format!(
            "case {case}\ninterpreter: {}{}\nnative: {}{}",
            text(&interpreted.stdout),
            text(&interpreted.stderr),
            text(&built.stdout),
            text(&built.stderr)
        );
        assert_eq!(text(&interpreted.stdout), text(&built.stdout), "the same page: {both}");
        assert_eq!(interpreted.status.code(), built.status.code(), "the same end: {both}");
        match case {
            0 => {
                assert!(built.status.success(), "{both}");
                let page = text(&built.stdout);
                let (first, mark, third) = (page.find("20"), page.find(MARK), page.find("25"));
                assert!(first < mark && mark < third && first.is_some() && third.is_some(), "the mark stands where row 2 was: {both}");
                assert_eq!(said(&interpreted), said(&built), "the same log: {both}");
                assert_eq!(said(&built), ["corvid: row 2 of 3 could not be shown by `share_row`: arithmetic error: division by zero"], "{both}");
            }
            1 => {
                assert!(built.status.success() && text(&built.stdout).contains(MARK), "{both}");
                assert_eq!(said(&interpreted), said(&built), "the same log: {both}");
                assert!(said(&built).iter().any(|line| line.starts_with("corvid: row 2 of 3 could not be shown by `pick_row`: index 5 out of bounds")), "{both}");
            }
            // Each engine stops as it stopped before `show_each` existed;
            // their stops are worded apart, so only the cause is compared.
            2 | 3 => {
                assert_eq!(built.status.code(), Some(1), "outside a row the program still stops: {both}");
                assert!(!text(&built.stdout).contains(MARK) && !text(&interpreted.stdout).contains(MARK), "{both}");
                assert!(text(&interpreted.stderr).contains("division by zero"), "{both}");
                assert_eq!(said(&built), ["corvid: runtime error: division by zero, at line 5"], "native stops with the line, as before: {both}");
            }
            4 => {
                assert_eq!(built.status.code(), Some(1), "the limit stops the run, not the row: {both}");
                assert!(!text(&built.stdout).contains(MARK) && !text(&interpreted.stdout).contains(MARK), "{both}");
                for output in [&interpreted, &built] {
                    assert!(text(&output.stderr).contains(NESTED_TOO_DEEP), "{both}");
                    assert!(!said(output).iter().any(|line| line.contains("could not be shown")), "no row is marked: {both}");
                }
            }
            5 | 6 => {
                assert!(built.status.success(), "{both}");
                let page = text(&built.stdout);
                let (first, mark, third) = (page.find("20"), page.find(MARK), page.find("25"));
                assert!(first < mark && mark < third && first.is_some() && third.is_some(), "the mark stands where row 2 was: {both}");
                assert_eq!(said(&interpreted), said(&built), "the same log: {both}");
                assert_eq!(said(&built), ["corvid: row 2 of 3 could not be shown by `line_row`: arithmetic error: division by zero"], "{both}");
            }
            7 => {
                assert_eq!(built.status.code(), Some(1), "outside a row a function value still stops the program: {both}");
                assert!(text(&interpreted.stderr).contains("division by zero") && text(&built.stderr).contains("division by zero"), "{both}");
            }
            _ => unreachable!(),
        }
    }
}
