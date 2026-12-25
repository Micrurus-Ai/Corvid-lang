//! One row that cannot be drawn no longer takes the page from everyone
//! (docs/proposals/one-row-that-cannot-be-shown.md, readiness item 235).
//!
//! A page lists three amounts with `show_each`; one has more places than
//! `"USD"` shows, so formatting it stops. The page answers `200` with the
//! two rows it could draw and Corvid's mark in the third's place, as text a
//! screen reader reads; the run's trace records the row's place and why;
//! the server's log has one line; and the person never sees the sentence.
//! The same list drawn with `map` still fails whole, as a page that did
//! not ask for it must.
//!
//! The built server draws the same page, records the same event in its
//! run's trace and writes the same line to its log.

mod serve_support;

use std::path::Path;
use std::process::{Child, Command, Stdio};

const AMOUNTS: &str = r#"import "std:ui" as ui
import "std:ui" use View

calc amount_row(text: String) -> List<View>:
    zero: Decimal = 0
    amount = match text.parse_decimal():
        Ok(parsed) -> parsed
        Err(why) -> zero
    return [ui.inline_text(text), ui.inline_text(amount.format_currency("USD", "en-US"))]

agent written() -> List<String>:
    return ["1.50", "1.005", "2.25"]

agent page() -> String:
    rows = written().show_each(amount_row)
    return ui.page("Amounts", [ui.h1("Amounts"), ui.table("Amounts", ["Written", "Shown"], rows)])

agent whole_page() -> String:
    rows = written().map(amount_row)
    return ui.page("Amounts", [ui.h1("Amounts"), ui.table("Amounts", ["Written", "Shown"], rows)])

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server amounts:
    route GET "/" -> html:
        return page()

    route GET "/whole" -> html:
        return whole_page()
"#;

const MARK: &str = r#"<td colspan="2"><span data-corvid-row-not-shown role="note">This row could not be shown.</span></td>"#;

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Running {
    /// Stop the server and give what it wrote to standard error.
    fn log(mut self) -> String {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let mut log = String::new();
        if let Some(mut pipe) = self.0.stderr.take() {
            let _ = std::io::Read::read_to_string(&mut pipe, &mut log);
        }
        log
    }
}

fn get(port: u16, path: &str) -> (u16, Option<String>, String) {
    let (status, headers, body) = serve_support::request_as(port, "GET", path, "text/plain", "", &[]).expect("the server answers");
    let run = headers.iter().find(|(name, _)| name == "corvid-run").map(|(_, run)| run.clone());
    (status, run, body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()))
}

fn start(command: &mut Command, traces: &Path) -> Running {
    command.env("CORVID_TEST_TRACE_DIR", traces).stderr(Stdio::piped());
    let (child, port) = serve_support::serve_on_its_own_port(command);
    Running(child, port)
}

/// The page with three rows, one that cannot be drawn: `200`, the two rows
/// and the mark, in order.
fn assert_marked_page(status: u16, page: &str, server: &str) {
    assert_eq!(status, 200, "{server}: {page}");
    let first = page.find("<td>1.50</td><td>$1.50</td>").unwrap_or_else(|| panic!("{server}: the first row is drawn: {page}"));
    let mark = page.find(MARK).unwrap_or_else(|| panic!("{server}: the second row is marked in its place: {page}"));
    let third = page.find("<td>2.25</td><td>$2.25</td>").unwrap_or_else(|| panic!("{server}: the third row is drawn: {page}"));
    assert!(first < mark && mark < third, "{server}: the mark stands where the row was: {page}");
    assert!(!page.contains("1.005") && !page.contains("never rounds"), "{server}: the person is shown neither the value nor the sentence: {page}");
}

#[test]
fn a_row_that_cannot_be_drawn_is_marked_and_the_page_is_answered() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), AMOUNTS).unwrap();
    let traces = dir.path().join("runs");

    let served = start(Command::new(env!("CARGO_BIN_EXE_corvid")).args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path()), &traces);
    let (status, run, page) = get(served.1, "/");
    assert_marked_page(status, &page, "corvid serve");

    // The run's trace holds where the row was, of how many, which calc
    // drew it, and why it stopped.
    let payload = row_not_shown(&traces, run, "corvid serve");
    assert_eq!((payload["position"].as_u64(), payload["of"].as_u64()), (Some(2), Some(3)), "{payload}");
    assert_eq!(payload["calc"], "amount_row", "{payload}");
    assert!(payload["reason"].as_str().is_some_and(|why| why.contains("formatting never rounds")), "{payload}");

    // A list that did not ask to be drawn a row at a time still fails whole.
    let (whole, _, whole_page) = get(served.1, "/whole");
    assert_eq!(whole, 500, "{whole_page}");

    let log = served.log();
    assert!(log.contains("corvid: row 2 of 3 could not be shown by `amount_row`: "), "the server's log has the row: {log}");

    // The built server draws the same page and records the row alike.
    let mut command = serve_support::built_server(dir.path());
    let built = start(&mut command, &traces);
    let (status, built_run, built_page) = get(built.1, "/");
    assert_marked_page(status, &built_page, "the built server");
    assert_eq!(built_page, page, "the two servers draw the page alike");
    assert_eq!(row_not_shown(&traces, built_run, "the built server"), payload, "the two servers record the row alike");
    let (whole, _, whole_page) = get(built.1, "/whole");
    assert_eq!(whole, 500, "the built server: a list drawn with `map` still fails whole: {whole_page}");
    let built_log = built.log();
    let line = |log: &str| log.lines().find(|line| line.starts_with("corvid: row ")).map(str::to_string);
    assert_eq!(line(&built_log), line(&log), "the two servers log the row alike: {built_log}");
}

/// The `row_not_shown` event in the trace of the run named `run`.
fn row_not_shown(traces: &Path, run: Option<String>, server: &str) -> serde_json::Value {
    let run = run.unwrap_or_else(|| panic!("{server}: the run is named in its answer"));
    let trace = std::fs::read_to_string(traces.join(format!("{run}.jsonl"))).unwrap_or_else(|_| panic!("{server}: the run's trace"));
    let event = trace
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|event| event["name"] == "row_not_shown")
        .unwrap_or_else(|| panic!("{server}: the trace records the row: {trace}"));
    event["payload"].clone()
}
