//! A record, a choice or an error type does the same whether the file that
//! uses it declares it or imports it, on `corvid run`, `corvid serve` and in
//! built programs and servers.
//!
//! The root file's imported types were a spelling of their own in the
//! lowered program, and what read only the other was silently wrong: an
//! imported error's `@status(404)` was answered `422`, a live page over an
//! imported record or choice was answered `500`, and `show_each` in an
//! imported file, where the spellings were
//! the other way round, stopped the page on the row it should have marked.

mod serve_support;

use std::path::Path;
use std::process::{Child, Command};

const KINDS: &str = r#"public type LendError:
    @status(404)
    | NotFound
    | Banned

public choice Shade:
    Light
    Dark

public type Tools:
    web_search: Bool
    limit: Int where between(1, 20)

public calc missing() -> LendError:
    return NotFound
"#;

const SERVER: &str = r#"
type Settings:
    tools: Tools
    shade: Shade
    other: Option<Shade>

calc editor(initial: Settings) -> ui.View:
    browser state settings = initial
    controls = ui.stack:
        ui.checkbox("Search", bind settings.tools.web_search)
        ui.field("Limit", bind settings.tools.limit)
        ui.segmented_choice("Shade", bind settings.shade)
    return ui.local_selection(settings, controls, ui.value(bind settings.shade))

action lend(book: Int) -> Result<Int, LendError> requires anyone:
    return Err(missing())

traces: none

server library:
    timeout: 30s
    page language: "en"
    route GET "/lend" -> json Result<Int, LendError>:
        return Err(missing())

    route GET "/edit" -> html:
        return ui.interactive_page("Settings", [editor(Settings(Tools(true, 5), Light, Some(Dark)))])
"#;

/// `program` with the types declared in its own file, and with them
/// imported from another.
fn both_ways(program: &str, used: &str) -> [(&'static str, String); 2] {
    let (imports, rest) = program.split_once("\n\n").map(|(head, rest)| (head.trim(), rest)).unwrap_or(("", program));
    [
        ("declared here", format!("{imports}\n\n{}\n{rest}", KINDS.replace("public ", ""))),
        ("imported", format!("{imports}\nimport \"./kinds\" use {used}\n\n{rest}")),
    ]
}

struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn servers(dir: &Path) -> [(&'static str, Running); 2] {
    let mut built = serve_support::built_server(dir);
    let (child, port) = serve_support::serve_on_its_own_port(&mut built);
    let built = Running(child, port);
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve);
    [("corvid serve", Running(child, port)), ("a built server", built)]
}

#[test]
fn an_imported_errors_status_and_a_live_page_over_imported_types_are_answered() {
    let program = format!("import \"std:ui\" as ui\n{SERVER}");
    let mut pages = Vec::new();
    for (way, source) in both_ways(&program, "LendError, Shade, Tools, missing") {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("kinds.cor"), KINDS).unwrap();
        std::fs::write(dir.path().join("main.cor"), source).unwrap();
        for (server, Running(_, port)) in &servers(dir.path()) {
            let ask = |method, path, body| {
                let (status, _, body) = serve_support::request(*port, method, path, body, &[]).expect("the server answers");
                (status, body)
            };
            let (route, answer) = ask("GET", "/lend", "");
            assert_eq!(route, 404, "{way}, {server}: {answer}");
            let (action, answer) = ask("POST", "/actions/lend", r#"{"book":1}"#);
            assert_eq!(action, 404, "{way}, {server}: {answer}");
            let (page, html) = ask("GET", "/edit", "");
            assert_eq!(page, 200, "{way}, {server}: {html}");
            pages.push((way, *server, html));
        }
    }
    for (way, server, html) in &pages[1..] {
        assert_eq!(html, &pages[0].2, "{way}, {server} draws the page the first did");
    }
}

/// What the program prints on each engine.
fn run(dir: &Path, target: &str) -> String {
    let ran = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["run", "--target", target, "main.cor"]).current_dir(dir).output().unwrap();
    assert!(ran.status.success(), "{target}: {}", String::from_utf8_lossy(&ran.stderr));
    String::from_utf8_lossy(&ran.stdout).trim_end().to_string()
}

#[test]
fn a_row_an_imported_file_cannot_draw_is_marked() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("rows.cor"),
        "import \"std:ui\" as ui\nimport \"std:ui\" use View\n\ncalc row(n: Int) -> View:\n    return ui.inline_text((100 / n).to_string())\n\npublic agent drawn(rows: List<Int>) -> String:\n    return ui.page(\"Rows\", [ui.fragment(rows.show_each(row))])\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("main.cor"), "import \"./rows\" as rows\n\nagent main() -> String:\n    return rows.drawn([5, 0])\n").unwrap();
    for target in ["interp", "native"] {
        let page = run(dir.path(), target);
        assert!(page.contains("20") && page.contains("This row could not be shown."), "{target}: {page}");
    }
}
