//! `corvid build --target web` shows the warnings of the page's event-handler
//! file, `src/events.cor`, at the author's own lines, as `corvid check`
//! shows them. It showed none: the file is compiled with generated component
//! handlers appended, so the build left its warnings out sooner than point at
//! generated lines. A warning never stops the build, and none points into the
//! generated handlers.

use std::path::Path;
use std::process::{Command, Output};

/// One component, so the build appends its generated click handlers to
/// `src/events.cor`.
const PAGE: &str = "traces: none\n\ncomponent ReadingCounter:\n    state pages_read = 0\n\n    text(\"Pages read this session: {pages_read}\")\n\n    button(\"Read one page\") on click:\n        pages_read += 1\n";

/// A calc with a parameter it never reads, on line 3, called by a browser
/// callback.
const ONE_WARNING: &str = "# Count what the reader adds.\n\ncalc step(current: Int, unused: Int) -> Int:\n    return current + 1\n\nbrowser callback add_pages(current: Int) -> Int:\n    return step(current, 2)\n";

const NO_WARNING: &str = "browser callback add_pages(current: Int) -> Int:\n    return current + 1\n";

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .expect("run corvid")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn project(events: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("src")).expect("src");
    std::fs::write(dir.path().join("src/main.cor"), PAGE).expect("write main");
    std::fs::write(dir.path().join("src/events.cor"), events).expect("write events");
    dir
}

#[test]
fn a_web_build_shows_the_event_handlers_warning_at_the_authors_line() {
    let dir = project(ONE_WARNING);
    let built = corvid(dir.path(), &["build", "src/main.cor", "--target", "web"]);
    let said = stderr(&built);
    assert!(built.status.success(), "a warning does not stop the build: {said}");
    assert!(String::from_utf8_lossy(&built.stdout).starts_with("built: "), "stdout is unchanged: {said}");
    assert!(said.contains("W0214"), "the build shows the unused parameter: {said}");
    assert!(said.contains("unused"), "the warning names the parameter: {said}");
    assert!(said.contains("events.cor:3:"), "the warning points at the author's line 3 of events.cor: {said}");
    assert!(said.contains("1 warning(s)."), "one warning, none from the generated handlers: {said}");
    // `corvid check` says the same of the file.
    let checked = stderr(&corvid(dir.path(), &["check", "src/events.cor"]));
    for expected in ["W0214", "events.cor:3:", "1 warning(s)."] {
        assert!(checked.contains(expected), "check shows {expected}: {checked}");
    }
}

#[test]
fn a_web_build_of_a_warning_free_event_file_shows_no_warnings() {
    let dir = project(NO_WARNING);
    let built = corvid(dir.path(), &["build", "src/main.cor", "--target", "web"]);
    let said = stderr(&built);
    assert!(built.status.success(), "the build succeeds: {said}");
    assert!(!said.contains("warning"), "no warning is shown, generated handlers included: {said}");
}
