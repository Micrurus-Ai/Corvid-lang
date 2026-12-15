//! `corvid --help` lists its commands in groups, by what a person is doing
//! (`docs/proposals/corvid-help-in-groups.md`).
//!
//! It listed about sixty commands in one block, in the order they were
//! added (market readiness item 130, from the second AI tester). Every
//! command is still on the page, once, under a heading; nothing is under
//! "Other"; and a command shows the first sentence of what it does.

use std::process::Command;

fn corvid(args: &[&str]) -> String {
    let ran = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).output().expect("corvid runs");
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

#[test]
fn the_first_page_groups_every_command_under_what_it_is_for() {
    let page = corvid(&["--help"]);
    // The groups, in the order a person meets them.
    let headings = ["Start:", "Write and check:", "Run:", "Database and background work:", "AI calls:", "People and approvals:", "Packages and capabilities:", "Ship:", "Proof of what was built:", "Maintain:", "Options:"];
    let mut from = 0;
    for heading in headings {
        let at = page[from..].find(&format!("\n{heading}\n")).unwrap_or_else(|| panic!("`{heading}` is missing or out of order:\n{page}"));
        from += at + 1;
    }
    // No block of everything, and nothing left without a group.
    assert!(!page.contains("\nCommands:\n") && !page.contains("\nOther:\n"), "{page}");
    // What a person looks for first is where they look.
    let under = |heading: &str| page.split(&format!("\n{heading}\n")).nth(1).and_then(|rest| rest.split("\n\n").next()).unwrap_or_default().to_string();
    for (heading, command) in [("Start:", "new"), ("Run:", "serve"), ("Run:", "run"), ("Write and check:", "check"), ("Database and background work:", "migrate"), ("AI calls:", "replay")] {
        assert!(under(heading).lines().any(|line| line.split_whitespace().next() == Some(command)), "`{command}` is not under `{heading}`:\n{page}");
    }
    // Each command is on the page once.
    let listed: Vec<&str> = page.lines().filter(|line| line.starts_with("  ") && !line.starts_with("   ")).filter_map(|line| line.split_whitespace().next()).filter(|name| !name.starts_with('-')).collect();
    let mut once = listed.clone();
    once.sort_unstable();
    once.dedup();
    assert!(listed.len() > 50 && listed.len() == once.len(), "{} listed, {} different:\n{page}", listed.len(), once.len());
    // One sentence a command: the rest is on the command's own page.
    assert!(page.contains("  fmt") && page.contains("Format Corvid source files\n"), "{page}");
    assert!(!page.contains("Defaults to project sources and tests"), "{page}");
    assert!(page.contains("corvid <command> --help"), "{page}");
}

#[test]
fn a_command_runs_and_explains_itself_as_before() {
    // The whole of a command's help is on its own page.
    assert!(corvid(&["fmt", "--help"]).contains("Defaults to project sources and tests"));
    // `corvid help` is the same first page.
    assert_eq!(corvid(&["help"]), corvid(&["--help"]));
    assert!(corvid(&["--version"]).starts_with("corvid "));
}
