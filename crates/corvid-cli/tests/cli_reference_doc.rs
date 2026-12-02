//! `docs/reference/cli.md` and the jobs guide name only commands and flags
//! that exist. Each
//! `corvid ...` line in its code blocks is run with `--help`: the command
//! path must be one `corvid` answers, and every `--flag` the line shows
//! must appear in that command's help. Found 2026-12-01: the page listed
//! `auth keys generate`, `jwt verify`, `approvals pending` and
//! `jobs dlq triage`, none of which exist.

use std::path::Path;
use std::process::Command;

/// The pages whose `corvid` lines are checked: the CLI reference and the
/// guides that teach a command family.
const PAGES: &[&str] = &["docs/reference/cli.md", "docs/guides/jobs.md"];

fn page(path: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)).unwrap()
}

/// The `corvid ...` lines inside the page's code blocks, without comments.
fn command_lines(page: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut in_code = false;
    for line in page.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code && line.starts_with("corvid ") {
            lines.push(line.split(" #").next().unwrap().trim().to_string());
        }
    }
    lines
}

fn is_word(token: &str) -> bool {
    token.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && token.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '|')
}

/// The command paths a line names (one per `a|b` alternative at a command
/// position) and the flags it shows.
fn parse(line: &str) -> (Vec<Vec<String>>, Vec<String>) {
    let tokens: Vec<&str> = line.split_whitespace().skip(1).collect();
    let path: Vec<&str> = tokens.iter().copied().take_while(|token| is_word(token)).collect();
    let mut paths = vec![Vec::new()];
    for word in path {
        paths = paths
            .into_iter()
            .flat_map(|prefix| {
                word.split('|').map(move |alternative| {
                    let mut next = prefix.clone();
                    next.push(alternative.to_string());
                    next
                })
            })
            .collect();
    }
    let flags = tokens
        .iter()
        .map(|token| token.trim_start_matches('[').trim_end_matches(']'))
        .filter(|token| token.starts_with("--"))
        .map(|token| token.split('=').next().unwrap().to_string())
        .collect();
    (paths, flags)
}

fn help(path: &[String]) -> Result<String, String> {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(path).arg("--help").output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if out.status.success() { Ok(text) } else { Err(text) }
}

#[test]
fn the_cli_docs_name_only_commands_and_flags_that_exist() {
    let lines: Vec<String> = PAGES
        .iter()
        .flat_map(|path| command_lines(&page(path)).into_iter().map(move |line| format!("{path}: {line}")))
        .collect();
    assert!(lines.len() > 30, "the pages' command lines were found ({})", lines.len());
    let mut wrong = Vec::new();
    for line in &lines {
        let (paths, flags) = parse(line.split_once(": ").unwrap().1);
        for path in paths {
            // A trailing positional value (`grant reviewer`) is not a
            // command; drop words from the end until `corvid` knows the path.
            let mut known = path.clone();
            let text = loop {
                match help(&known) {
                    Ok(text) => break Some(text),
                    Err(_) if known.len() > 1 => {
                        known.pop();
                    }
                    Err(_) => break None,
                }
            };
            let Some(text) = text else {
                wrong.push(format!("`{line}`: `corvid {}` is not a command", path.join(" ")));
                continue;
            };
            // One dropped word is a positional value only when the command
            // it follows takes no subcommand; otherwise it names one that
            // does not exist.
            if known.len() < path.len() && (path.len() - known.len() > 1 || text.contains("Commands:")) {
                wrong.push(format!("`{line}`: `corvid {}` is not a command (only `corvid {}` is)", path.join(" "), known.join(" ")));
                continue;
            }
            for flag in &flags {
                if flag != "--help" && flag != "--version" && !text.contains(flag.as_str()) {
                    wrong.push(format!("`{line}`: `corvid {}` has no `{flag}`", known.join(" ")));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "the docs name what does not exist:\n{}", wrong.join("\n"));
}
