//! A component-only `src/main.cor` has no server, so `corvid build --target
//! web` writes one that serves the component as a page, appended after the
//! author's text. Without a `traces:` line the page still serves people, so
//! the recording choice must be declared; the error said so at lines 12-14
//! of `src/main.cor`, lines of the generated server the author's file does
//! not have. It now points at the author's `component` and gives the line
//! to add, and no error points past the author's text.

use std::path::Path;
use std::process::{Command, Output};

/// Nine lines, no server and no `traces:`; the component starts on line 3.
const PAGE: &str = "# A page that counts the pages read.\n\ncomponent ReadingCounter:\n    state pages_read = 0\n\n    text(\"Pages read this session: {pages_read}\")\n\n    button(\"Read one page\") on click:\n        pages_read += 1\n";

fn build(page: &str) -> (Output, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("src")).expect("src");
    std::fs::write(dir.path().join("src/main.cor"), page).expect("write main");
    let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["build", "src/main.cor", "--target", "web"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .output()
        .expect("run corvid");
    (output, dir)
}

/// Every `main.cor:LINE:` location the output names.
fn main_lines(said: &str) -> Vec<usize> {
    said.match_indices("main.cor:")
        .filter_map(|(at, matched)| {
            let rest = &said[at + matched.len()..];
            rest.split(':').next()?.parse().ok()
        })
        .collect()
}

#[test]
fn a_component_page_without_traces_is_refused_at_the_authors_component() {
    let (built, _dir) = build(PAGE);
    let said = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(!built.status.success(), "the recording choice is never defaulted: {said}");
    assert!(said.contains("E0723"), "the error keeps its code: {said}");
    assert!(said.contains("component `ReadingCounter`"), "the error names the author's component: {said}");
    assert!(said.contains("traces: none"), "the error gives the line to add: {said}");
    let lines = main_lines(&said);
    assert!(!lines.is_empty(), "the error names a place in main.cor: {said}");
    assert!(lines.iter().all(|&line| line == 3), "every location is the author's component on line 3, none in the generated server: {said}");
}

#[test]
fn a_component_page_with_traces_none_builds() {
    let (built, dir) = build(&format!("traces: none\n\n{PAGE}"));
    let said = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "the declared page builds: {said}");
    assert!(dir.path().join("target/web.tar").is_file(), "the bundle is written: {said}");
}
