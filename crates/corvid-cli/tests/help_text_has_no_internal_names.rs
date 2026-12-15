//! No command's help shows a name only the people who built Corvid know.
//!
//! `corvid --help` said "Slice 33Q17b", "(B43)", "Phase 40" and "(33M)":
//! the roadmap's names for the work that added a command or a flag. They
//! mean nothing to a user (market readiness item 130, from the second AI
//! tester). This test asks every command and subcommand for its help and
//! refuses those names, so a new flag cannot bring one back.

use std::process::Command;

fn help(path: &[String]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(path).arg("--help").output().expect("corvid runs");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The subcommands a help page lists: under `Commands:`, or, on the
/// first page, under each group's heading. A heading is a line at the
/// margin that ends with a colon; `Options:` and `Arguments:` head no
/// commands.
fn subcommands(help: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut heading = "";
    for line in help.lines() {
        if !line.starts_with(' ') && line.trim_end().ends_with(':') {
            heading = line.trim_end();
        } else if !matches!(heading, "" | "Options:" | "Arguments:") && !heading.starts_with("Usage") && line.starts_with("  ") && !line.starts_with("   ") {
            if let Some(name) = line.split_whitespace().next().filter(|name| *name != "help") {
                found.push(name.to_string());
            }
        }
    }
    found
}

/// `33Q17a`, `35V2`, `43T`, `40K`, `33M`: two digits, a capital, then
/// digits and at most one small letter. A size such as `10MB` is not one.
fn is_slice_code(word: &str) -> bool {
    let bytes = word.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_digit() || !bytes[1].is_ascii_digit() || !bytes[2].is_ascii_uppercase() {
        return false;
    }
    let rest = &bytes[3..];
    let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
    matches!(&rest[digits..], [] | [b'a'..=b'z'])
}

/// `B43`: the backlog's numbering.
fn is_backlog_code(word: &str) -> bool {
    word.len() >= 2 && word.len() <= 4 && word.starts_with('B') && word[1..].bytes().all(|b| b.is_ascii_digit())
}

/// The internal names in one line of help, as they appear.
fn internal_names(line: &str) -> Vec<String> {
    let words: Vec<&str> = line.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let mut found = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let next_has_digit = words.get(at + 1).is_some_and(|next| next.bytes().next().is_some_and(|b| b.is_ascii_digit()));
        if is_slice_code(word) || is_backlog_code(word) {
            found.push(word.to_string());
        } else if (word.eq_ignore_ascii_case("slice") || *word == "Phase") && next_has_digit {
            found.push(format!("{word} {}", words[at + 1]));
        }
    }
    if line.contains("-inv-") {
        found.push("-inv-".to_string());
    }
    found
}

#[test]
fn the_matcher_knows_an_internal_name_from_an_ordinary_word() {
    for line in ["Slice 33Q17b: alias", "needs (B43).", "the friends-and-family (33M) round", "Inspect Phase 40 stores", "under `35V2-P43-T`", "slice 47a made", "in 21-inv-G-cli"] {
        assert!(!internal_names(line).is_empty(), "{line}");
    }
    for line in ["at most 10MB per file", "a SHA-256 hash of 64 characters", "port 8080", "HTTP 404", "the first phase of a deploy", "a slice of the list", "version 0.2.3", "Base64 text"] {
        assert_eq!(internal_names(line), Vec::<String>::new(), "{line}");
    }
}

#[test]
fn no_commands_help_shows_an_internal_name() {
    let mut waiting = vec![Vec::<String>::new()];
    let (mut seen, mut found) = (0, Vec::new());
    while let Some(path) = waiting.pop() {
        let text = help(&path);
        seen += 1;
        for line in text.lines() {
            for name in internal_names(line) {
                found.push(format!("corvid {}: `{name}` in: {}", path.join(" "), line.trim()));
            }
        }
        for name in subcommands(&text) {
            let mut next = path.clone();
            next.push(name);
            waiting.push(next);
        }
    }
    // The walk reached the whole tree, not only the first page.
    assert!(seen > 100, "only {seen} help pages were read");
    assert!(found.is_empty(), "help text names internal work:\n{}", found.join("\n"));
}
