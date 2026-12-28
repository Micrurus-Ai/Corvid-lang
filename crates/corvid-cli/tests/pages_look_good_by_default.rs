//! A page served by Corvid has a look unless it brings its own
//! (`docs/proposals/pages-look-good-by-default.md`).
//!
//! `corvid serve` adds one stylesheet, Corvid's own, to every HTML page
//! that has no styling. A page whose author supplied CSS is left exactly
//! as it is. The pages Corvid itself makes use the same stylesheet, and
//! the starter board has no CSS or HTML in its source.

mod serve_support;

use std::path::Path;
use std::process::{Command, Stdio};

const LOOK: &str = "<link rel=\"stylesheet\" data-corvid-look href=\"/target/wasm/page-look.css\">";

const PROGRAM: &str = r#"import "std:ui" as ui

traces: none

server pages:
    route GET "/plain" -> html:
        return ui.page("Plain", [ui.h1("Plain"), ui.text("No styling was written.")])

    route GET "/own" -> html:
        return ui.styled_page("en", "Own", "body { color: rebeccapurple }", [ui.text("The author's look.")])

    route GET "/none" -> html:
        return ui.styled_page("en", "None", "", [ui.text("No look at all.")])

    route GET "/inline" -> html:
        return ui.page("Inline", [ui.trusted_markup("<style>p { color: green }</style>"), ui.text("Styled in the body.")])
"#;

fn corvid(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir);
    command
}

fn page(port: u16, path: &str) -> (u16, Vec<(String, String)>, String) {
    let browser = vec![("Accept".to_string(), "text/html".to_string())];
    let (status, headers, body) = serve_support::request(port, "GET", path, "", &browser).unwrap_or_else(|| panic!("GET {path} answers"));
    (status, headers, body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()))
}

#[test]
fn a_page_with_no_styling_gets_the_look_and_a_page_with_its_own_is_left_alone() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("src")).unwrap();
    std::fs::write(home.path().join("src/main.cor"), PROGRAM).unwrap();
    std::fs::write(home.path().join("corvid.toml"), "name = \"pages\"\nversion = \"0.1.0\"\n").unwrap();
    let mut command = corvid(home.path());
    command.args(["serve", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let plain = page(port, "/plain");
    let own = page(port, "/own");
    let none = page(port, "/none");
    let inline = page(port, "/inline");
    let look = page(port, "/target/wasm/page-look.css");
    let _ = child.kill();
    let _ = child.wait();

    // The link goes in the head, once, and nothing else about the page changes.
    assert_eq!(plain.0, 200, "{}", plain.2);
    assert_eq!(plain.2.matches(LOOK).count(), 1, "{}", plain.2);
    // The app's icon is linked first, then the look.
    let icon = corvid_runtime::page_icon::ICON_LINK;
    assert!(plain.2.contains(&format!("<title>Plain</title>{icon}{LOOK}</head>")), "{}", plain.2);
    assert_eq!(
        // Without the live region a page with the look has first in `main`.
        plain.2.replace(LOOK, "").replace(icon, "").replace(corvid_runtime::page_look::NOTICE_REGION, ""),
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Plain</title></head><body><main><h1>Plain</h1><p>No styling was written.</p></main></body></html>"
    );
    // The author's CSS, an empty `style`, and a `style` in the body each mean the author has the look.
    for (name, served) in [("own", &own), ("none", &none), ("inline", &inline)] {
        assert_eq!(served.0, 200, "{name}: {}", served.2);
        assert!(!served.2.contains("data-corvid-look"), "`/{name}` was given Corvid's look: {}", served.2);
    }
    assert!(own.2.contains("<style>body { color: rebeccapurple }</style>"), "{}", own.2);
    // The stylesheet is served, as a stylesheet, and follows light and dark.
    assert_eq!(look.0, 200);
    let kind = look.1.iter().find(|(name, _)| name == "content-type").map(|(_, value)| value.as_str()).unwrap_or("");
    assert!(kind.starts_with("text/css"), "{kind}");
    assert!(look.2.contains("prefers-color-scheme: dark") && look.2.contains("[data-corvid-card-columns]"), "{}", &look.2[..look.2.len().min(300)]);
}

#[test]
fn the_starter_board_has_no_css_or_html_in_its_source_and_is_served_with_the_look() {
    let home = tempfile::tempdir().unwrap();
    let made = corvid(home.path()).args(["new", "board"]).output().unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let project = home.path().join("board");
    let source = std::fs::read_to_string(project.join("src/main.cor")).unwrap();
    for written_by_hand in ["<style", "<div", "<script", "<p ", "View(\"<", "trusted_markup"] {
        assert!(!source.contains(written_by_hand), "the board's source has `{written_by_hand}` in it");
    }
    assert!(source.contains("ui.card_columns(columns)"), "the board is not built from `ui.card_columns`");

    for arguments in [vec!["migrate", "up"], vec!["run", "src/main.cor", "--target", "interp"]] {
        let ran = corvid(&project).args(&arguments).output().unwrap();
        assert!(ran.status.success(), "corvid {arguments:?}: {}", String::from_utf8_lossy(&ran.stderr));
    }
    let mut command = corvid(&project);
    command.args(["serve", "--dev-sign-in", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let sign_in = page(port, "/auth/dev");
    let (status, headers, _) = serve_support::request_as(port, "POST", "/auth/dev", "application/x-www-form-urlencoded", "name=ada&role=editor", &[]).unwrap();
    assert_eq!(status, 302);
    let cookie = headers
        .iter()
        .filter(|(name, _)| name == "set-cookie")
        .filter_map(|(_, value)| value.split(';').next())
        .collect::<Vec<_>>()
        .join("; ");
    let browser = vec![("Accept".to_string(), "text/html".to_string()), ("Cookie".to_string(), cookie)];
    let (status, _, board) = serve_support::request(port, "GET", "/", "", &browser).unwrap();
    let board = board.as_str().map(str::to_string).unwrap_or_else(|| board.to_string());
    let _ = child.kill();
    let _ = child.wait();

    // The page Corvid makes for signing in uses the same look as the application's own.
    assert_eq!(sign_in.0, 200, "{}", sign_in.2);
    assert!(sign_in.2.contains(LOOK) && !sign_in.2.contains("<style"), "{}", sign_in.2);
    assert_eq!(status, 200, "{board}");
    assert!(board.contains(LOOK) && !board.contains("<style"), "{board}");
    // The columns of cards, their status line and their script come from the component.
    assert!(board.contains("<div id=\"board-columns\" data-corvid-card-columns>"), "{board}");
    assert!(board.contains("<p id=\"move-outcome\" role=\"status\"></p>") && board.contains("/target/wasm/project-board.js"), "{board}");
    assert!(board.contains("<h1>Project board</h1>") && board.contains("Plan the release"), "{board}");
    // What a person does to the board, and what was done, are in a panel
    // at the side; the cards are the content beside it, after it.
    assert!(source.contains("ui.side_panel("), "the board has no side panel");
    let panel = board.find("<div data-corvid-side-panel><aside aria-label=").expect("a side panel on the page");
    let cards = board.find("<div id=\"board-columns\"").unwrap();
    let panel_ends = board[panel..].find("</aside>").unwrap() + panel;
    assert!(panel < cards && panel_ends < cards, "the cards are inside the panel, or before it: {board}");
    let inside = &board[panel..panel_ends];
    assert!(inside.contains("action=\"/actions/ask\"") && inside.contains("data-corvid-activity"), "{inside}");
}
