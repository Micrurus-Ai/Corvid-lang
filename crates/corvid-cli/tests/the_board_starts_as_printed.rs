//! The steps `corvid new board` prints work as printed
//! (`docs/launch/breadth-test.md`, finding 14).
//!
//! A first visitor types what the command tells them to. This test does
//! the same: it reads the commands out of the printed "Next steps" and
//! runs each one, in order, in the new project. The last one serves the
//! board, and the address printed under them signs a person in and shows
//! the cards. A step that stops with an error fails here.
//!
//! There are two commands between nothing and the board: `corvid new
//! board` and the one it prints (`docs/proposals/two-commands-to-the-board.md`).
//! The new project already has its database and its two cards.

mod serve_support;

use std::path::Path;
use std::process::{Command, Stdio};

fn corvid(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir);
    // A visitor has no identity provider set up.
    for key in ["CORVID_OAUTH_GOOGLE_CLIENT_ID", "CORVID_OAUTH_GOOGLE_CLIENT_SECRET"] {
        command.env_remove(key);
    }
    command
}

#[test]
fn every_printed_step_runs_and_the_board_opens() {
    let home = tempfile::tempdir().unwrap();
    let made = corvid(home.path()).args(["new", "board"]).output().unwrap();
    let printed = String::from_utf8_lossy(&made.stdout).to_string();
    assert!(made.status.success(), "{printed}{}", String::from_utf8_lossy(&made.stderr));

    let steps: Vec<Vec<&str>> = printed
        .lines()
        .skip_while(|line| !line.starts_with("Next steps:"))
        .filter_map(|line| line.strip_prefix("  corvid "))
        .map(|step| step.split_whitespace().collect())
        .collect();
    let (serve, before) = steps.split_last().expect("printed steps");
    assert_eq!(serve.first(), Some(&"serve"), "the last step serves the board: {printed}");
    assert!(printed.contains("  cd board"), "{printed}");
    // Nothing is left to run before serving: the project was made ready, and says so.
    assert!(before.is_empty(), "a step is printed before serving: {printed}");
    assert!(printed.contains("with its local database and two cards to start with"), "{printed}");

    let project = home.path().join("board");
    // The project's own README gives the same commands, word for word.
    let readme = std::fs::read_to_string(project.join("README.md")).unwrap();
    for step in steps.iter().filter(|step| step[0] != "check") {
        let command = format!("corvid {}", step.join(" "));
        assert!(readme.contains(&command), "the README does not give `{command}`:\n{readme}");
    }
    for step in before {
        let ran = corvid(&project).args(step).output().unwrap();
        assert!(
            ran.status.success(),
            "`corvid {}` failed as printed:\n{}{}",
            step.join(" "),
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
    }

    // The seed a person may still run by hand adds nothing to a board that has its cards.
    let seeded_again = corvid(&project).args(["run", "src/main.cor", "--target", "interp"]).output().unwrap();
    assert!(seeded_again.status.success() && String::from_utf8_lossy(&seeded_again.stdout).contains("already has its cards"), "{seeded_again:?}");

    // The printed command, on a port of its own so tests can run together.
    let mut command = corvid(&project);
    command.args(serve).args(["--listen", "127.0.0.1:0"]).stderr(Stdio::piped());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    // The printed address is the application's own; a browser that is not
    // signed in is sent from it to the sign-in page, where `editor` is ticked.
    assert!(printed.contains("open http://127.0.0.1:8080 and") && printed.contains("`editor`"), "{printed}");
    let browser = vec![("Accept".to_string(), "text/html".to_string())];
    // Followed as a browser follows it: to the application's way of
    // signing in, which on this computer is the development page.
    let mut address = "/".to_string();
    for _ in 0..3 {
        let (status, headers, _) = serve_support::request(port, "GET", &address, "", &browser).expect("the address answers");
        match headers.iter().find(|(name, _)| name == "location") {
            Some((_, next)) if status == 303 || status == 302 => address = next.clone(),
            _ => break,
        }
    }
    assert!(address.starts_with("/auth/dev"), "a browser opening the board's address arrives at `{address}`, not the sign-in page");
    let signed_in = serve_support::request_as(port, "POST", "/auth/dev", "application/x-www-form-urlencoded", "name=ada&role=editor", &[]);
    let (status, headers, body) = signed_in.expect("the sign-in page answers");
    let cookies: Vec<String> = headers
        .iter()
        .filter(|(name, _)| name == "set-cookie")
        .filter_map(|(_, value)| value.split(';').next().map(str::to_string))
        .collect();
    let board = serve_support::request(port, "GET", "/", "", &[("Cookie".to_string(), cookies.join("; "))]);
    let _ = child.kill();
    let _ = child.wait();

    assert_eq!(status, 302, "{body}");
    let (status, _, page) = board.expect("the board answers");
    let page = page.as_str().map(str::to_string).unwrap_or_else(|| page.to_string());
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("Plan the release") && page.contains("Move to Done"), "{page}");
    assert_eq!(page.matches("<small>#").count(), 2, "the board starts with two cards, however often it was seeded: {page}");
}
