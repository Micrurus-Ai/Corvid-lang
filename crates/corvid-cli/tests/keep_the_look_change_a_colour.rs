//! A page keeps Corvid's look and changes a few named values of it
//! (`docs/proposals/keep-the-look-change-a-colour.md`).
//!
//! A page that brought any CSS of its own lost the whole look, so changing
//! one colour meant starting from nothing (market readiness item 140).
//! `ui.accent`, `ui.corners` and `ui.typeface` each change one value and
//! leave the stylesheet in place. A value that cannot be used is refused
//! by name, and the page is not sent with the default in its place.

mod serve_support;

use std::process::{Command, Stdio};

const LOOK: &str = "<link rel=\"stylesheet\" data-corvid-look href=\"/target/wasm/page-look.css\">";

const PROGRAM: &str = r##"import "std:ui" as ui

traces: none

server pages:
    route GET "/plain" -> html:
        return ui.page("Plain", [ui.h1("Plain")])

    route GET "/ours" -> html:
        return ui.page("Ours", [ui.accent("#7c3aed"), ui.corners(6), ui.typeface("IBM Plex Sans"), ui.h1("Ours")])

    route GET "/pale" -> html:
        return ui.page("Pale", [ui.accent("#fd0"), ui.h1("Pale")])

    route GET "/not-a-colour" -> html:
        return ui.page("Bad", [ui.accent("purple-ish"), ui.h1("Bad")])

    route GET "/too-round" -> html:
        return ui.page("Bad", [ui.corners(400), ui.h1("Bad")])

    route GET "/not-a-name" -> html:
        return ui.page("Bad", [ui.typeface("Georgia; } body { display: none"), ui.h1("Bad")])
"##;

#[test]
fn a_page_keeps_the_look_and_changes_its_accent_corners_and_typeface() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("src")).unwrap();
    std::fs::write(home.path().join("src/main.cor"), PROGRAM).unwrap();
    std::fs::write(home.path().join("corvid.toml"), "name = \"pages\"\nversion = \"0.1.0\"\n").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(home.path()).args(["serve", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let page = |path: &str| {
        let browser = vec![("Accept".to_string(), "text/html".to_string())];
        let (status, _, body) = serve_support::request(port, "GET", path, "", &browser).unwrap_or_else(|| panic!("GET {path} answers"));
        (status, body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()))
    };
    let (plain, ours, pale) = (page("/plain"), page("/ours"), page("/pale"));
    let refused = [page("/not-a-colour"), page("/too-round"), page("/not-a-name")];
    let look = page("/target/wasm/page-look.css");
    let _ = child.kill();
    let _ = child.wait();

    // A page that names no value is exactly as before.
    assert!(plain.1.contains(&format!("{LOOK}</head>")) && !plain.1.contains("data-corvid-look-values"), "{}", plain.1);

    // The stylesheet stays, and the values follow it, so they are the ones it draws with.
    assert_eq!(ours.0, 200, "{}", ours.1);
    let values = "<style data-corvid-look-values>:root{--accent:#7c3aed;--solid:#7c3aed;--on-solid:#ffffff;--ring:rgba(124,58,237,.32);--radius:6px;--sans:\"IBM Plex Sans\",var(--sans-own);}</style>";
    assert!(ours.1.contains(&format!("{LOOK}{values}</head>")), "{}", ours.1);
    // On a pale accent the text is dark, so it can be read.
    assert!(pale.1.contains("--solid:#ffdd00;--on-solid:#111113;"), "{}", pale.1);
    // The stylesheet draws from the values a page may change.
    for drawn in ["background: var(--solid)", "color: var(--on-solid)", "a { color: var(--accent)", "border-radius: var(--radius)", "var(--sans)"] {
        assert!(look.1.contains(drawn), "the stylesheet does not draw with `{drawn}`");
    }

    // A value that cannot be used is refused by name; no page is sent with the default in its place.
    for ((status, said), named) in refused.iter().zip(["`ui.accent(\"purple-ish\")`: an accent is a hex colour", "`ui.corners(400)`: corners are a whole number of pixels from 0 to 32", "`ui.typeface("]) {
        assert_eq!(*status, 500, "{said}");
        assert!(said.contains(named) && !said.contains("<h1>"), "{said}");
    }
}
