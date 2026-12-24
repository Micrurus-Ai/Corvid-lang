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
//! miss the next one added. A string is read whole however many lines it
//! runs over, so a message whose task name sat on its second line, as
//! `(slice 41M pending ...)` did, is found.
//!
//! It also reads every page a reader reads: the README, the reference, the
//! guides and the book. Among them are pages written from source the
//! string check cannot see as a message: the error reference, written from
//! the diagnostics' doc comments; the core semantics page, written from
//! the guarantee registry that `corvid contract list` and `corvid claim
//! --explain` also print; and the function reference, written from the
//! standard library's comments. A page that said a feature "shipped (slice
//! 46g)" or pointed at "Roadmap: Phase 20b" on a roadmap that names no
//! phases told a reader nothing they could follow.

use std::path::{Path, PathBuf};

/// A tour's `roadmap` field records the work the tour came from, and
/// neither `corvid tour` (`render_topic_card` in `corvid-cli/src/tour.rs`)
/// nor the playground (`ExampleMeta` in `corvid-browser/src/examples.rs`)
/// shows it. Its other fields are shown and are held to the rule.
const NOT_PRINTED: (&str, &str) = ("corvid-tour-catalog/src/lib.rs", "roadmap: ");

/// The pages a reader reads, held to the same rule as a message: every
/// page under these folders, read through every folder below them.
///
/// Three of them are written from source the string check cannot see as
/// a message: `docs/reference/errors.md` from the diagnostics' doc
/// comments, `docs/reference/core-semantics.md` from the guarantee
/// registry, and `docs/reference/functions.md` from the comments in
/// `std/*.cor` and the builtin methods' doc comments. A line there
/// changes where it is written from, and the page is then regenerated.
///
/// The project's own records are not held to it, because they are
/// histories of the work, read by the people who do it, and a task's name
/// is how they find it: `dev-log/`, `learnings/`, and under `docs/` the
/// `archive/`, `proposals/`, `roadmap/`, `launch/`, `internals/`,
/// `meta/`, `releases/` and `phases/` folders and the roadmaps.
const READER_FOLDERS: &[&str] = &["docs/reference", "docs/guides", "docs/book"];

/// Single reader pages outside those folders.
const READER_PAGES: &[&str] = &["README.md"];

fn markdown_pages(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|error| panic!("{}: {error}", dir.display())).flatten() {
        let path = entry.path();
        if path.is_dir() {
            markdown_pages(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "md") {
            found.push(path);
        }
    }
}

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

/// Whether `text` has `word`, in any case, followed directly by a number
/// or a lettered part: `Phase 21`, `slice 9`, `Slice 38K`, `slice C-2`.
fn followed_by_a_number(text: &str, word: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.match_indices(word).any(|(at, _)| {
        let starts_a_word = at == 0 || !lower.as_bytes()[at - 1].is_ascii_alphanumeric();
        let after = &text.as_bytes()[at + word.len()..];
        starts_a_word
            && (after.first().is_some_and(u8::is_ascii_digit)
                || after.len() >= 3 && after[0].is_ascii_uppercase() && after[1] == b'-' && after[2].is_ascii_digit())
    })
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

/// `B37`, `B09`: a task's bare code, a capital B and two digits.
fn is_a_bare_task_code(word: &str) -> bool {
    let bytes = word.as_bytes();
    bytes.len() == 3 && bytes[0] == b'B' && bytes[1].is_ascii_digit() && bytes[2].is_ascii_digit()
}

/// `33Q4`, `33R5b`, `33S0`: two digits, a capital, a digit, then digits
/// and at most one small letter.
fn is_a_slice_code(word: &str) -> bool {
    let bytes = word.as_bytes();
    if bytes.len() < 4 || !bytes[0].is_ascii_digit() || !bytes[1].is_ascii_digit() || !bytes[2].is_ascii_uppercase() || !bytes[3].is_ascii_digit() {
        return false;
    }
    let rest = &bytes[4..];
    let digits = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
    matches!(&rest[digits..], [] | [b'a'..=b'z'])
}

/// Words of the same shape as a task's part that are not one: a standard,
/// an encoding, a format's version.
const NOT_TASK_PARTS: &[&str] = &["UTF", "SHA", "ISO", "RFC", "AES", "TLS", "PDF", "HTTP", "UTC", "GMT", "COR", "SKU"];

/// `FV-2`, `NL-3d`, `TE-3`, `GM-4`: two or three capitals, a dash, digits
/// and at most one small letter, as the tasks' parts are named.
fn has_a_tasks_part(text: &str) -> bool {
    let bytes = text.as_bytes();
    (0..bytes.len()).any(|at| {
        if at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'-') {
            return false;
        }
        let capitals = bytes[at..].iter().take_while(|byte| byte.is_ascii_uppercase()).count();
        if !(2..=3).contains(&capitals) || bytes.get(at + capitals) != Some(&b'-') || NOT_TASK_PARTS.contains(&&text[at..at + capitals]) {
            return false;
        }
        let after = &bytes[at + capitals + 1..];
        let digits = after.iter().take_while(|byte| byte.is_ascii_digit()).count();
        let end = digits + usize::from(after.get(digits).is_some_and(u8::is_ascii_lowercase));
        (1..=2).contains(&digits) && !after.get(end).is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
    })
}

/// A timestamp such as `1970-01-01T00:00:00Z`, whose `01T00` has a slice
/// code's shape.
fn is_a_timestamp(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.windows(6).any(|w| w[0] == b'-' && w[1].is_ascii_digit() && w[2].is_ascii_digit() && w[3] == b'T' && w[4].is_ascii_digit() && w[5].is_ascii_digit())
}

/// The internal name `text` carries, if any.
fn internal_name(text: &str) -> Option<&'static str> {
    if followed_by_a_number(text, "phase ") {
        Some("a phase number")
    } else if followed_by_a_number(text, "slice ") {
        Some("a slice number")
    } else if text.contains("-inv-") {
        Some("an invention task's name")
    } else if !is_a_timestamp(text) && text.split(|c: char| !c.is_ascii_alphanumeric()).any(is_a_slice_code) {
        Some("a task code")
    } else if has_a_task_and_part(text) {
        Some("a task and its part")
    } else if has_a_tasks_part(text) {
        Some("a task's part")
    } else if text.split(|c: char| !c.is_ascii_alphanumeric()).any(is_a_bare_task_code) {
        Some("a task's code")
    } else {
        None
    }
}

/// Every string literal in `code`, with the line it starts on, read whole
/// across lines. A `\` that ends a line joins the next line's text to it,
/// as Rust does. Comments are skipped, a character literal such as `'"'`
/// opens no string, and a raw string `r#"…"#` is read to its own end.
fn string_literals(code: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = code.chars().collect();
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut found = Vec::new();
    let (mut at, mut line) = (0, 1);
    while at < chars.len() {
        let c = chars[at];
        let next = chars.get(at + 1).copied();
        if c == '\n' {
            line += 1;
            at += 1;
        } else if c == '/' && next == Some('/') {
            while at < chars.len() && chars[at] != '\n' {
                at += 1;
            }
        } else if c == '/' && next == Some('*') {
            at += 2;
            while at < chars.len() && !(chars[at] == '*' && chars.get(at + 1) == Some(&'/')) {
                line += usize::from(chars[at] == '\n');
                at += 1;
            }
            at += 2;
        } else if c == '\'' {
            if next == Some('\\') {
                // `'\''`, `'\n'`, `'\u{2014}'`: past the escaped character.
                at += 3;
                while at < chars.len() && chars[at] != '\'' {
                    at += 1;
                }
                at += 1;
            } else if chars.get(at + 2) == Some(&'\'') {
                at += 3;
            } else {
                at += 1;
            }
        } else if c == 'r'
            && (at == 0 || !ident(chars[at - 1]) || chars[at - 1] == 'b' && (at < 2 || !ident(chars[at - 2])))
            && matches!(next, Some('"' | '#'))
        {
            let hashes = chars[at + 1..].iter().take_while(|&&c| c == '#').count();
            if chars.get(at + 1 + hashes) != Some(&'"') {
                at += 1;
                continue;
            }
            let start = at + 2 + hashes;
            let closes = |end: usize| chars[end] == '"' && (1..=hashes).all(|k| chars.get(end + k) == Some(&'#'));
            let mut end = start;
            while end < chars.len() && !closes(end) {
                end += 1;
            }
            let text: String = chars[start..end].iter().collect();
            let lines = text.matches('\n').count();
            found.push((line, text));
            line += lines;
            at = end + 1 + hashes;
        } else if c == '"' {
            let (start, mut end, mut lines) = (line, at + 1, 0);
            let mut text = String::new();
            while end < chars.len() && chars[end] != '"' {
                if chars[end] == '\\' && matches!(chars.get(end + 1), Some('\n' | '\r')) {
                    end += 1;
                    while end < chars.len() && chars[end].is_whitespace() {
                        lines += usize::from(chars[end] == '\n');
                        end += 1;
                    }
                } else if chars[end] == '\\' {
                    text.extend(chars[end..(end + 2).min(chars.len())].iter());
                    end += 2;
                } else {
                    lines += usize::from(chars[end] == '\n');
                    text.push(chars[end]);
                    end += 1;
                }
            }
            found.push((start, text));
            line += lines;
            at = end + 1;
        } else {
            at += 1;
        }
    }
    found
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
        let text = std::fs::read_to_string(&file).unwrap();
        // A file's own tests follow its code.
        let lines: Vec<&str> = text.lines().take_while(|line| !line.trim_start().starts_with("#[cfg(test)]")).collect();
        for (number, string) in string_literals(&lines.join("\n")) {
            let code = lines[number - 1].trim_start();
            if code.starts_with("#[doc") || code.starts_with("#![doc") {
                continue;
            }
            if shown.contains(NOT_PRINTED.0) && code.starts_with(NOT_PRINTED.1) {
                continue;
            }
            if let Some(what) = internal_name(&string) {
                found.push(format!("{shown}:{number}: {what}: {}", string.trim()));
            }
        }
    }
    assert!(found.is_empty(), "{} strings name an internal task; say what is not built and what to do instead:\n{}", found.len(), found.join("\n"));
}

#[path = "support/reader_lines.rs"]
mod reader_lines;

/// Only the words a reader sees. Keep link labels, skip their destinations
/// and code spans, including spans delimited by more than one backtick.
fn short_task(line: &str) -> Option<&str> {
    let mut rest = line;
    while !rest.is_empty() {
        let end = rest.find(['`', ']']).unwrap_or(rest.len());
        for word in rest[..end].split(|c: char| !c.is_alphanumeric() && c != '_') {
            let word = word.trim_matches('_');
            if is_short_task(word) {
                return Some(word);
            }
        }
        rest = &rest[end..];
        if let Some(after) = rest.strip_prefix("](") {
            rest = after.split_once(')').map_or(after, |(_, tail)| tail);
        } else if let Some(after) = rest.strip_prefix(']') {
            rest = after;
        } else if !rest.is_empty() {
            let after = rest.trim_start_matches('`');
            let ticks = &rest[..rest.len() - after.len()];
            rest = after.split_once(ticks).map_or(after, |(_, tail)| tail);
        }
    }
    None
}

fn is_short_task(word: &str) -> bool {
    match word {
        "MP3" => return false, // Audio format.
        "MD5" => return false, // Digest algorithm.
        "4o" => return false, // Model name in gpt-4o.
        "00Z" => return false, // UTC seconds in the Unix epoch.
        _ => {}
    }
    let bytes = word.as_bytes();
    let Some(first) = bytes.first() else { return false };
    if first.is_ascii_digit() {
        let suffix = word.trim_start_matches(|c: char| c.is_ascii_digit());
        return suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_alphabetic();
    }
    if !first.is_ascii_uppercase() {
        return false;
    }
    let tail = &word[1..];
    let suffix = tail.trim_start_matches(|c: char| c.is_ascii_digit());
    // E or W followed by four digits identifies an error or a warning a
    // reader can look up (`corvid explain`, the error reference).
    if matches!(*first, b'E' | b'W') && tail.len() == 4 && suffix.is_empty() {
        return false;
    }
    suffix.len() < tail.len() && (suffix.is_empty() || suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_lowercase())
}

#[test]
fn short_names_are_refused_in_prose_only() {
    for name in ["52i", "46g", "20h", "45m", "43Q", "B09", "B05", "G3a", "N4", "P7a"] {
        assert_eq!(short_task(&format!("see [{name}](guide.md)")), Some(name));
    }
    assert_eq!(short_task("MP3 MD5 E0242 W0103 45 minutes `B09` ``a ` 52i`` [plan](50i-plan.md)"), None);
    assert_eq!(short_task("`46b` and (51a)"), Some("51a"));
    assert_eq!(short_task("_20h_"), Some("20h"));
    let mut fences = reader_lines::Fences::default();
    for line in ["~~~~text", "52i", "~~~", "N4", "~~~~"] {
        match fences.read(line) {
            reader_lines::Line::Code(language) => assert_eq!(language, "text"),
            reader_lines::Line::Boundary => {}
            reader_lines::Line::Prose => panic!("read code as prose"),
        }
    }
    assert!(matches!(fences.read("52i"), reader_lines::Line::Prose));
}

#[test]
fn no_reader_page_names_an_internal_task() {
    let repository = crates().parent().expect("the repository").to_path_buf();
    let mut pages: Vec<PathBuf> = READER_PAGES.iter().map(|page| repository.join(page)).collect();
    for folder in READER_FOLDERS {
        markdown_pages(&repository.join(folder), &mut pages);
    }
    assert!(pages.len() > 80, "the reader pages were not found: {} pages", pages.len());
    let mut found = Vec::new();
    for page in pages {
        let shown = page.strip_prefix(&repository).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&page).unwrap_or_else(|error| panic!("{shown}: {error}"));
        let mut fences = reader_lines::Fences::default();
        for (number, line) in text.lines().enumerate() {
            let short = match fences.read(line) {
                reader_lines::Line::Prose => short_task(line),
                _ => None,
            };
            if let Some(what) = internal_name(line).or(short) {
                found.push(format!("{shown}:{}: {what}: {}", number + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "{} lines of the pages a reader reads name an internal task; say what is true today, or link the list where the work now lives. A generated page changes where it is written from (a diagnostic's doc comment, a guarantee's description, a comment in std/*.cor) and is then regenerated:\n{}",
        found.len(),
        found.join("\n")
    );
}

#[test]
fn a_string_is_read_whole_across_its_lines() {
    let code = "fn f() {\n    let c = '\"';\n    // \"Phase 9\" in a comment\n    anyhow!(\n        \"not yet wired \\\n         (slice 41M pending)\"\n    );\n    let raw = r#\"a \"quoted\" word\"#;\n}\n";
    let strings = string_literals(code);
    assert_eq!(strings, vec![(5, "not yet wired (slice 41M pending)".to_string()), (8, "a \"quoted\" word".to_string())]);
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
        "is interpreter-only in 33R5b; cdylib bridging lands later",
        "a caught failure has no native form yet (failure values FV-2)",
        "native calls of those are planned (NL-3d)",
        "bundled via the 33Q4 presence-conditional COPY",
        "local models in the browser are a placement decision (B37)",
        "an encrypted table column is tracked in B09.",
        "not yet wired (slice 41M pending for ms365/calendar/files)",
        "Slice 50i — UNTRUSTED content reached",
        "Slice 38K's `WorkerPool`",
        "records a per-job trace (slice C-2)",
        "phase 35-E test-coverage gap",
        "the retired declarations (RD-1)",
        "## Jobs (Phase 38)",
    ] {
        assert!(internal_name(shown).is_some(), "not refused: {shown}");
    }
    for plain in [
        "`replay` expressions are not compiled to native code yet",
        "Phase one of the migration",
        "a slice of the list",
        "a Slice of 3 rows",
        "the subphase 2 of",
        "send 1 to 80 characters",
        "the B2B plan",
        "a BLOB of 10 bytes",
        "1970-01-01T00:00:00Z",
        "text is UTF-8, hashed with SHA-256",
        "%PDF-1.7",
        "the issue COR-12",
        "10MB at most",
        "an ID-token claim",
        "the colour #B10000",
        "paper of size B5",
    ] {
        assert_eq!(internal_name(plain), None, "refused: {plain}");
    }
}
