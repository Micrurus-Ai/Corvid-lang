//! No message a user reads names a task only the people who built Corvid
//! know.
//!
//! A native build of a program that uses `replay` was told the feature
//! "lands in Phase 21 slice 21-inv-E-4"; a table on another engine was told
//! Postgres is "on the roadmap (B09 P4 and P5)". Those are the project's
//! own names for pieces of work and tell a user nothing (market readiness
//! item 99). The messages now say what is not built and what to do.
//!
//! This reads the source of every crate and refuses such a name in a string
//! outside tests and comments, so a new message cannot bring one back. It
//! reads strings, not what is printed: a refusal for something not built is
//! reached only by a program that uses it, and one test per refusal would
//! miss the next one added.

use std::path::{Path, PathBuf};

/// Files whose strings with such names are not shown to a user as a
/// message, each with why. Filed on the readiness list (item 99) to be
/// brought under the rule.
const NOT_MESSAGES: &[(&str, &str)] = &[
    ("corvid-tour-catalog/src/lib.rs", "each tour's `roadmap` field, which `corvid tour` does not print"),
    ("corvid-guarantees/src/", "the guarantee registry records the piece of work a guarantee came from"),
];

fn crates() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().expect("crates/").to_path_buf()
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a directory").flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !matches!(name.as_str(), "target" | "tests" | "benches" | "fixtures" | "examples") {
                sources(&path, found);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
            found.push(path);
        }
    }
}

/// Whether `text` has `word` followed directly by a digit: `Phase 21`,
/// `slice 9`, `33S3`.
fn followed_by_a_digit(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| text[at + word.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

/// `B09 P6`, `B14 RT-3`, `B10-3b`: a capital B, two digits, then a part.
fn has_a_task_and_part(text: &str) -> bool {
    let bytes = text.as_bytes();
    (0..bytes.len().saturating_sub(4)).any(|at| {
        bytes[at] == b'B'
            && (at == 0 || !bytes[at - 1].is_ascii_alphanumeric())
            && bytes[at + 1].is_ascii_digit()
            && bytes[at + 2].is_ascii_digit()
            && (text[at + 3..].starts_with(" P") && bytes.get(at + 5).is_some_and(u8::is_ascii_digit) || text[at + 3..].starts_with(" RT-") || bytes[at + 3] == b'-' && bytes[at + 4].is_ascii_digit())
    })
}

/// The internal name `text` carries, if any.
fn internal_name(text: &str) -> Option<&'static str> {
    if followed_by_a_digit(text, "Phase ") {
        Some("a phase number")
    } else if followed_by_a_digit(text, "slice ") {
        Some("a slice number")
    } else if text.contains("-inv-") {
        Some("an invention task's name")
    } else if followed_by_a_digit(text, "33S") {
        Some("a task code")
    } else if has_a_task_and_part(text) {
        Some("a task and its part")
    } else {
        None
    }
}

/// The parts of `line` inside double quotes. Close enough for a search: a
/// line whose string runs over from the line before is read whole.
fn quoted(line: &str) -> Vec<&str> {
    let parts: Vec<&str> = line.split('"').collect();
    if parts.len() < 3 {
        return if line.trim_start().starts_with(|c: char| c.is_alphanumeric() || c == '`') && line.trim_end().ends_with('\\') { vec![line] } else { Vec::new() };
    }
    parts.iter().skip(1).step_by(2).copied().collect()
}

#[test]
fn no_string_outside_tests_names_an_internal_task() {
    let root = crates();
    let mut files = Vec::new();
    sources(&root, &mut files);
    assert!(files.len() > 500, "the crates' sources were not found: {} files", files.len());
    let mut found = Vec::new();
    for file in files {
        let shown = file.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if NOT_MESSAGES.iter().any(|(part, _)| shown.contains(part)) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        for (number, line) in text.lines().enumerate() {
            // A file's own tests follow its code.
            if line.trim_start().starts_with("#[cfg(test)]") {
                break;
            }
            let code = line.trim_start();
            if code.starts_with("//") || code.starts_with("#[doc") || code.starts_with("#![doc") {
                continue;
            }
            for string in quoted(line) {
                if let Some(what) = internal_name(string) {
                    found.push(format!("{shown}:{}: {what}: {}", number + 1, string.trim()));
                }
            }
        }
    }
    assert!(found.is_empty(), "{} strings name an internal task; say what is not built and what to do instead:\n{}", found.len(), found.join("\n"));
}

#[test]
fn the_names_refused_are_the_ones_that_were_shown() {
    for shown in [
        "native codegen for replay expressions lands in Phase 21 slice 21-inv-E-4",
        "ships in a later commit of 21-inv-H-5-stacked",
        "Postgres and MySQL are on the roadmap (B09 P4 and P5)",
        "is interpreter-only in 33S3",
        "live subscriptions arrive in B14 RT-3",
        "(slice 9 lands the proof)",
        "arrives in B10-3b",
    ] {
        assert!(internal_name(shown).is_some(), "not refused: {shown}");
    }
    for plain in [
        "`replay` expressions are not compiled to native code yet",
        "Phase one of the migration",
        "a slice of the list",
        "send 1 to 80 characters",
        "the B2B plan",
        "a BLOB of 10 bytes",
    ] {
        assert_eq!(internal_name(plain), None, "refused: {plain}");
    }
}
