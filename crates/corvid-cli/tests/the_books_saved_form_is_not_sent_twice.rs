//! The browser chapter's form example saves once.
//!
//! Its save route used to answer the `POST` with the page itself, so a
//! person who reloaded sent the form again and the term was saved twice
//! (market readiness item 133, from the second AI tester). It now answers
//! a document that moves the browser on, to the address `address_for`
//! writes for the search route. This test takes the example's two
//! files from the chapter itself, serves them, and posts the form as a
//! browser does. Design: `docs/proposals/a-saved-form-is-not-sent-twice.md`.
//!
//! What a browser then does with that document (one form sent after a
//! reload, the destination in the address bar) was measured in headless
//! Chromium on 2026-12-14 and is in the proposal; a test here cannot
//! reload a browser.

mod serve_support;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The fenced block of `chapter` whose first line is `# <file>`.
fn file_from_the_chapter(chapter: &str, file: &str) -> String {
    let marker = format!("\n# {file}\n");
    let start = chapter.find(&marker).unwrap_or_else(|| panic!("the chapter shows `{file}`")) + marker.len();
    let end = chapter[start..].find("\n```").expect("the block ends") + start;
    chapter[start..end].to_string() + "\n"
}

#[test]
fn the_save_route_moves_the_browser_on_to_a_page_it_can_reload() {
    let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).expect("the repository").to_path_buf();
    let chapter = std::fs::read_to_string(repository.join("docs/book/19-browser-views.md")).unwrap().replace("\r\n", "\n");

    let home = tempfile::tempdir().unwrap();
    let project = home.path();
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("corvid.toml"), "name = \"notes\"\nversion = \"0.1.0\"\n").unwrap();
    // The chapter has several examples with a `src/main.cor`; this one
    // is the example that starts with `src/search.cor`.
    let example = &chapter[chapter.find("\n# src/search.cor\n").expect("the form example")..];
    for file in ["src/search.cor", "src/main.cor"] {
        std::fs::write(project.join(file), file_from_the_chapter(example, file)).unwrap();
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(project).args(["serve", "src/main.cor", "--listen", "127.0.0.1:0"]).env("CORVID_IO_ROOT", project).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    let browser = vec![("Accept".to_string(), "text/html,application/xhtml+xml".to_string()), ("Referer".to_string(), "http://localhost/".to_string())];
    let (status, headers, answer) = serve_support::request_as(port, "POST", "/save", "application/x-www-form-urlencoded", "term=owls&limit=5", &browser).expect("the save route answers");
    let (after, _, landing) = serve_support::request(port, "GET", "/search?term=owls&limit=5", "", &browser).expect("the page it moves on to answers");
    let _ = child.kill();
    let _ = child.wait();

    let answer = answer.as_str().map(str::to_string).unwrap_or_else(|| answer.to_string());
    // A redirect in HTTP's own words, for a program as for a browser: see
    // the other address, with a `GET`.
    assert_eq!(status, 303, "{answer}");
    assert!(headers.iter().any(|(name, value)| name == "location" && value == "/search?term=owls&limit=5"), "{headers:?}");
    // The term was saved.
    assert_eq!(std::fs::read_to_string(project.join("saved-search.txt")).unwrap(), "owls");
    // The answer is not the page: it moves the browser on, at once, to an
    // address that is a plain `GET`.
    // The address is the search route's own, with the term just saved,
    // written by `address_for` and escaped for the attribute it sits in.
    assert!(answer.contains("<meta http-equiv=\"refresh\" content=\"0;url=/search?term=owls&amp;limit=5\" data-corvid-moved>"), "{answer}");
    assert!(!answer.contains("<form"), "the answer to the POST holds no form to send again: {answer}");
    assert_eq!(after, 200, "{landing}");
    let landing = landing.as_str().map(str::to_string).unwrap_or_else(|| landing.to_string());
    assert!(landing.contains("owls"), "the page it lands on is the search for the saved term: {landing}");
}
