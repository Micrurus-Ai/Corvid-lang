//! The error reference (`docs/reference/errors.md`), generated from the
//! diagnostic kinds themselves: each kind's declared code (its `code()`
//! match) and its doc comment. A drift test regenerates it and fails when
//! the committed file differs, so the reference cannot fall behind a new
//! or reworded error ([diagnostic codes](../../../docs/proposals/diagnostic-codes.md)
//! DC-3). Run the test with `CORVID_UPDATE_SNAPSHOTS=1` to rewrite it.

use std::collections::BTreeMap;

mod fixes;

const DRIVER_SOURCES: [&str; 9] = [
    include_str!("pipeline/mod.rs"),
    include_str!("pipeline/priced_budgets.rs"),
    include_str!("pipeline/connector_names.rs"),
    include_str!("pipeline/constant_calls.rs"),
    include_str!("pipeline/model_imports.rs"),
    include_str!("table_schema.rs"),
    include_str!("build/mod.rs"),
    include_str!("contract_closure.rs"),
    include_str!("connector_startup.rs"),
];

/// The diagnostic kind enums, read as source: (area label, enum name, file).
const KIND_SOURCES: &[(&str, &str, &str)] = &[
    ("lexer", "LexErrorKind", include_str!("../../corvid-syntax/src/errors.rs")),
    ("parser", "ParseErrorKind", include_str!("../../corvid-syntax/src/errors.rs")),
    ("names", "ResolveErrorKind", include_str!("../../corvid-resolve/src/errors.rs")),
    ("checker", "TypeErrorKind", include_str!("../../corvid-types/src/errors/error_kind.rs")),
    ("checker", "TypeWarningKind", include_str!("../../corvid-types/src/errors/warning_kind.rs")),
];

/// Diagnostics the driver builds itself, and startup refusals, which have
/// no kind enum to carry a doc comment. `every_written_code_is_described`
/// holds this table to the codes the source actually writes.
const OTHER_CODES: &[(&str, &str, &str)] = &[
    ("E0269", "constant evaluation", "An expression made only of constants and calls to calcs can never succeed: evaluated while compiling, it fails every time (an arithmetic fault, a broken refinement, an index out of range)."),
    ("W0252", "priced budget", "An agent's `@budget` that the compiler could not check, because what the agent can cost has no bound: the message names each reason, as the application contract gives them (a call with no `max_tokens` from its prompt or its model, text with no longest length, the deployment's default model, an image on a model with no published ceiling). Where the agent's effects declare costs, the budget was checked against those, and the warning says it was not checked against what the models charge. The budget is still held while the program runs."),
    ("W0213", "constant evaluation", "A constant expression that calls a calc was not evaluated while compiling, because it needs more steps than the compiler allows; it is evaluated when run."),
    ("E0330", "ModuleLoadError::FileNotFound", "An imported module's file does not exist."),
    ("E0331", "ModuleLoadError::ReadError", "An imported module's file could not be read."),
    ("E0332", "ModuleLoadError::HashMismatch", "An imported module's content does not match its pinned `hash:sha256:`."),
    ("E0333", "ModuleLoadError::RemoteImportMissingHash", "A remote import has no `hash:sha256:` pin, so it is not fetched."),
    ("E0334", "ModuleLoadError::RemoteFetchError", "A remote import could not be fetched."),
    ("E0335", "ModuleLoadError::PackageLockMissing", "A package import, with no package lock file to resolve it."),
    ("E0336", "ModuleLoadError::PackageLockError", "The package lock file could not be read or is invalid."),
    ("E0337", "ModuleLoadError::PackageNotLocked", "A package import that the lock file does not list."),
    ("E0338", "ModuleLoadError::Cycle", "Modules import each other in a cycle."),
    ("E0339", "model import", "An imported model file could not be opened: it is missing, not a model Corvid reads, invalid, or its backend was not built into this corvid."),
    ("E0340", "model import", "An imported model file does not match its pinned `hash:sha256:`."),
    ("E0341", "model declaration", "Two files of the program declare different models under one name; a model is known by its name across the program."),
    ("E0343", "ModuleLoadError::ImportNeedsAFile", "A relative or package import in a source compiled with no file. Such an import is found from the folder of the importing file, so the program is compiled from its file; a `std:` import needs no file."),
    ("E0344", "ModuleLoadError::PythonFileOutsideProject", "`import python \"../...\"` names a file outside the project. The project is the nearest folder with a `corvid.toml`, or the program's own folder."),
    ("E0345", "connector name", "Two files of the program declare connectors of one name, connector operations of one name, or a connector operation and a tool of one name; a connector operation runs by its name across the program."),
    ("E0650", "table schema", "Two modules of the program declare a table with the same name."),
    ("E0651", "table schema", "A table's indexes cannot be derived from its keys, unique rules and queries."),
    ("E0652", "table schema", "A `searched approximately` column's approximate index cannot be named within Postgres's identifier limit."),
    ("E1001", "native build", "The program cannot be built as native code yet; the message names what stops it."),
    ("E1002", "server build", "A route cannot run in a built server yet; the message names the route and why, and `corvid serve` runs it."),
    ("E5204", "startup refusal", "`corvid serve` refuses to start: a declared contract (such as a route's `requires`) has no runtime path that enforces it."),
    ("E5205", "startup refusal", "`corvid serve` refuses to start: a connector's mode, host or credential is not allowed or not resolved."),
];

/// Codes no error is given any more, because what they refused now works
/// or was removed: (code, the kind that gave it, what it was and why it
/// went). A code is never reused (`docs/stability.md`), so a retired code
/// stays here and `no_code_in_use_is_a_retired_one` holds the rule.
const RETIRED_CODES: &[(&str, &str, &str)] = &[
    ("E0062", "ParseErrorKind::MockOfModuleMember", "Refused a `mock` that named a tool or prompt through a module imported whole, `mock ai.lookup(...)`, before that was built. It is built: a mock names its target the way a call does."),
    ("E0272", "TypeErrorKind::LocalTypeDependsOnArm", "Refused a read, after a `match` or in a later arm, of a name its arms bound with different types. A name a pattern binds now belongs to its arm, so every such read is `E0346`."),
    ("E0274", "TypeErrorKind::LocalMayHaveNoValueInArm", "Refused a `match` arm that read a name only an earlier arm's pattern could give a value. A name a pattern binds now belongs to its arm, so every such read is `E0346`."),
    ("W0703", "TypeWarningKind::VariantStatusNotAnswered", "Warned that no server answered a returned error with its case's `@status(code)`. Both servers now do."),
];

/// The areas codes are grouped by, by their first three characters.
const AREAS: &[(&str, &str)] = &[
    ("E00", "Lexer and parser"),
    ("E01", "Effects, approval and secrets"),
    ("E02", "Types"),
    ("E03", "Names and imports"),
    ("E04", "JSON and records"),
    ("E05", "Scalars: decimals, time, currency, bytes, text"),
    ("E06", "Tables and databases"),
    ("E07", "Actions, routes and the browser"),
    ("E08", "Connectors"),
    ("E09", "Streams, prompts, tools and agents"),
    ("E10", "Builds and targets"),
    ("E52", "Identity, access and startup"),
    ("W01", "Warnings: effects and replay"),
    ("W02", "Warnings: types"),
    ("W03", "Warnings: names"),
    ("W05", "Warnings: scalars"),
    ("W07", "Warnings: identity"),
    ("W09", "Warnings: streams and schedules"),
];

#[derive(Clone)]
struct Entry {
    kind: String,
    meaning: String,
}

/// Every declared code: its kind and what it means.
fn entries() -> BTreeMap<String, Entry> {
    let mut entries = BTreeMap::new();
    for (_, enum_name, source) in KIND_SOURCES {
        let source = source.replace("\r\n", "\n");
        let docs = variant_docs(&source, enum_name);
        for (kind, code) in code_match(&source, enum_name) {
            let meaning = docs.get(&kind).cloned().unwrap_or_default();
            entries.insert(code, Entry { kind: format!("{enum_name}::{kind}"), meaning });
        }
    }
    for (code, kind, meaning) in OTHER_CODES {
        entries.insert(code.to_string(), Entry { kind: kind.to_string(), meaning: meaning.to_string() });
    }
    entries
}

fn method<'a>(source: &'a str, enum_name: &str, name: &str) -> Option<&'a str> {
    let header = format!("impl {enum_name} {{");
    let body = source
        .match_indices(&header)
        .map(|(start, _)| {
            let block = &source[start..];
            &block[..block[1..].find("\nimpl ").map_or(block.len(), |end| end + 1)]
        })
        .find_map(|block| block.find(&format!("pub fn {name}(&self)")).map(|at| &block[at..]))?;
    Some(&body[..body.find("\n    }\n").expect("end of diagnostic method")])
}

/// The `Self::Kind { .. } => "CODE"` arms of `enum_name`'s `code()`.
fn code_match(source: &str, enum_name: &str) -> Vec<(String, String)> {
    let body = method(source, enum_name, "code").expect("diagnostic code method");
    body.lines()
        .filter(|line| line.contains("=> \""))
        .map(|line| {
            let kind = line.split_whitespace().next().unwrap().trim_start_matches("Self::").to_string();
            (kind, line.split('"').nth(1).unwrap().to_string())
        })
        .collect()
}

/// Each variant of `enum_name` and its doc comment, joined into one line.
fn variant_docs(source: &str, enum_name: &str) -> BTreeMap<String, String> {
    let start = source.find(&format!("pub enum {enum_name}")).unwrap_or_else(|| panic!("`enum {enum_name}`"));
    let body = &source[start..];
    let body = &body[..body.find("\n}\n").expect("end of enum")];
    let mut docs = BTreeMap::new();
    let mut pending: Vec<&str> = Vec::new();
    let mut depth = 0usize;
    for line in body.lines().skip(1) {
        let trimmed = line.trim();
        if depth == 0 {
            if let Some(doc) = trimmed.strip_prefix("///") {
                pending.push(doc.trim());
                continue;
            }
            if trimmed.starts_with("#[") || trimmed.is_empty() {
                continue;
            }
            let name: String = trimmed.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            if !name.is_empty() && name.chars().next().unwrap().is_ascii_uppercase() {
                docs.insert(name, pending.join(" ").trim().to_string());
            }
            pending.clear();
        }
        depth += line.matches('{').count();
        depth = depth.saturating_sub(line.matches('}').count());
    }
    docs
}

/// One code's entry in the reference: the diagnostic kind that declares
/// it and what it means. Read from the same kinds the reference page is
/// generated from, so a tool explaining a code cannot drift from the docs.
pub fn explain(code: &str) -> Option<(String, String)> {
    let code = code.trim();
    entries().remove(code).map(|entry| (entry.kind, entry.meaning)).or_else(|| {
        RETIRED_CODES
            .iter()
            .find(|(retired, ..)| *retired == code)
            .map(|(_, kind, meaning)| (kind.to_string(), format!("Retired; no error gives this code any more. {meaning}")))
    })
}

/// The reference, as `docs/reference/errors.md` holds it.
pub fn error_reference() -> String {
    render(&entries(), &fixes::codes())
}

/// The page for these codes and these codes with a fix.
fn render(entries: &BTreeMap<String, Entry>, fixes: &std::collections::BTreeSet<String>) -> String {
    let mut out = String::from(
        "# Error codes\n\n\
         Every diagnostic Corvid prints carries a code, such as `[E0208] error: type mismatch`.\n\
         Each error declares its own code, so a code never changes when its message is reworded,\n\
         and no two errors share one. A code is never reused for a different error.\n\
         Codes are grouped by area. `E` marks an error and `W` a warning.\n\n\
         This page is generated from the compiler's diagnostic kinds by\n\
         `corvid-driver/src/error_reference.rs`, and a test fails when it falls behind.\n",
    );
    // No total of codes, or of codes with a fix, is written here: every
    // pull request that adds a code would rewrite that one line, and two
    // of them merged would leave it one short with no conflict to say so
    // (`two_added_codes_merge_into_the_page_both_would_generate`). The
    // launch check counts the rows of this page when it runs.
    out.push_str(
        "\n`Yes` in the Help column means the code can show a fix on a `help:` line, \
         for some or all of what you might write.\n",
    );
    for (prefix, title) in AREAS {
        let in_area: Vec<_> = entries.iter().filter(|(code, _)| code.starts_with(prefix)).collect();
        if in_area.is_empty() {
            continue;
        }
        out.push_str(&format!("\n## {prefix}xx: {title}\n\n| Code | Error | Meaning | Help |\n| --- | --- | --- | --- |\n"));
        for (code, entry) in in_area {
            let help = if fixes.contains(code) { "Yes" } else { "No" };
            let meaning = entry.meaning.replace('|', "\\|");
            out.push_str(&format!("| `{code}` | `{}` | {meaning} | {help} |\n", entry.kind));
        }
    }
    out.push_str(
        "\n## Retired codes\n\n\
         No error gives these codes any more. Each keeps its number, which is never given to another error.\n\n\
         | Code | Was | What it refused |\n| --- | --- | --- |\n",
    );
    for (code, kind, meaning) in RETIRED_CODES {
        out.push_str(&format!("| `{code}` | `{kind}` | {} |\n", meaning.replace('|', "\\|")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_reference_holds_the_words_for_first_mistakes() {
        use crate::Diagnostic;
        use corvid_syntax::errors::{LexError, LexErrorKind as L, ParseError, ParseErrorKind as P};
        let span = corvid_ast::Span::new(0, 0);
        let lex = |kind| Diagnostic::from(LexError { kind, span });
        let parse = |kind| Diagnostic::from(ParseError { kind, span });
        for (error, words) in [
            (lex(L::TabIndentation), "replace the tab with spaces to line up with the other lines in this block"),
            (lex(L::InconsistentDedent { found: 2, inner: 4, outer: 0 }), "use 4 spaces to stay in this block or 0 to return to the block around it"),
            (parse(P::UnexpectedEof), "check the last unfinished line and line up each statement with the others in its block"),
            (parse(P::UnexpectedIndent), "line this up with the previous statement, or end the line above with `:` to start a block"),
            (parse(P::ExpectedBlock), "indent the next line under the line ending in `:`"),
            (parse(P::EmptyBlock), "write `pass` on an indented line if this block should do nothing"),
            (parse(P::UnexpectedToken { got: "the number `7`".into(), expected: "a name".into() }), "write a name such as `reviewer` here"),
            (parse(P::ReservedWordAsName { word: "tool" }), "use another name, such as `tool_name`: write `tool_name` here and wherever this name is used"),
        ] {
            assert_eq!(error.hint.as_deref(), Some(words), "{}", error.code);
            assert!(fixes::codes().contains(error.code));
        }
    }

    #[test]
    fn error_reference_counts_codes_with_help() {
        let page = error_reference();
        let count = page.lines().filter(|line| line.ends_with("| Yes |")).count();
        let total = entries().len();
        println!("{count} of {total} diagnostic codes have help");
        assert!(count >= 212, "fewer diagnostic codes carry a fix");
        assert_eq!(count, fixes::codes().len(), "a code with a fix whose row does not say so");        for (code, help) in [("E0208", "Yes"), ("E0330", "Yes"), ("E0331", "No"), ("W0213", "No")] {
            let row = page.lines().find(|line| line.starts_with(&format!("| `{code}` |"))).unwrap();
            assert!(row.ends_with(&format!("| {help} |")), "{row}");
        }
    }

    fn reference_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reference/errors.md")
    }

    /// The committed reference is what the kinds generate.
    #[test]
    fn the_error_reference_matches_the_diagnostic_kinds() {
        let generated = error_reference();
        if std::env::var("CORVID_UPDATE_SNAPSHOTS").is_ok() {
            std::fs::write(reference_path(), &generated).unwrap();
        }
        let committed = std::fs::read_to_string(reference_path()).unwrap_or_default().replace("\r\n", "\n");
        assert!(
            committed == generated,
            "docs/reference/errors.md is out of date; rerun this test with CORVID_UPDATE_SNAPSHOTS=1"
        );
    }

    /// Two pull requests that each add a code, branched from the same
    /// `main`, each regenerate the page against that `main`. Git merges
    /// the two pages line by line, so the merged page is true only if
    /// adding a code adds that code's own lines and changes no other
    /// line. A line that sums over every code (a count) is rewritten by
    /// both: to the same text, which git merges without a conflict and
    /// leaves one code short, or to different text, which conflicts.
    #[test]
    fn two_added_codes_merge_into_the_page_both_would_generate() {
        let all = entries();
        let fixes = fixes::codes();
        // One code with a fix and one without, in different areas, so
        // neither pull request's rows sit next to the other's.
        let (x, y) = ("E0002", "E0208");
        assert!(fixes.contains(x) && fixes.contains(y), "both added codes show a fix, as a new code usually does");
        let without = |codes: &[&str]| {
            let mut kept = all.clone();
            for code in codes {
                kept.remove(*code).expect("a code in the reference");
            }
            kept
        };
        let page = |codes: &[&str]| {
            let entries = without(codes);
            let fixes = fixes.iter().filter(|code| entries.contains_key(*code)).cloned().collect();
            render(&entries, &fixes).lines().map(str::to_string).collect::<Vec<_>>()
        };
        let base = page(&[x, y]);
        let with_x = page(&[y]);
        let with_y = page(&[x]);
        let with_both = page(&[]);
        for (added, page) in [(x, &with_x), (y, &with_y)] {
            let changed: Vec<_> = base.iter().filter(|line| !page.contains(line)).collect();
            assert!(changed.is_empty(), "adding {added} rewrote lines another pull request may also rewrite: {changed:?}");
        }
        // Merging the two insertions into the base gives what generating
        // with both codes gives.
        let merged: Vec<_> = with_both
            .iter()
            .filter(|line| base.contains(line) || with_x.contains(line) || with_y.contains(line))
            .cloned()
            .collect();
        assert_eq!(merged, with_both, "the merged page is missing a line that generating with both codes writes");
        assert_eq!(with_both.len(), base.len() + (with_x.len() - base.len()) + (with_y.len() - base.len()));
    }

    /// Every code is in an area the reference lists, and every kind says
    /// what it means.
    #[test]
    fn every_code_has_an_area_and_a_meaning() {
        for (code, entry) in entries() {
            assert!(AREAS.iter().any(|(prefix, _)| code.starts_with(prefix)), "{code} ({}) is in no area", entry.kind);
            assert!(!entry.meaning.is_empty(), "{code} ({}) has no doc comment to say what it means", entry.kind);
        }
    }

    /// A retired code is never given to another error, and `explain`
    /// still says what it was.
    #[test]
    fn no_code_in_use_is_a_retired_one() {
        let live = entries();
        for (code, kind, _) in RETIRED_CODES {
            assert!(!live.contains_key(*code), "{code} is retired ({kind}) and must not be reused");
            let (explained_kind, meaning) = explain(code).expect("a retired code is explained");
            assert_eq!(explained_kind, *kind);
            assert!(meaning.starts_with("Retired"), "{meaning}");
        }
        assert!(error_reference().contains("| `E0062` | `ParseErrorKind::MockOfModuleMember` |"));
    }

    // That no meaning names a piece of the project's own work is held by
    // `corvid-cli/tests/messages_name_no_internal_tasks.rs`, which reads
    // the committed reference this module writes with the one check every
    // message is held to.

    /// Every code the driver and its startup checks write literally is in
    /// the table above, and the table names no code nothing writes.
    #[test]
    fn every_written_code_is_described() {
        let sources = DRIVER_SOURCES.map(|source| source.replace("\r\n", "\n"));
        let mut written = std::collections::BTreeSet::new();
        for source in &sources {
            for piece in source.split("code: \"").skip(1) {
                written.insert(piece[..5].to_string());
            }
            for piece in source.split("\"E52").skip(1) {
                written.insert(format!("E52{}", &piece[..2]));
            }
        }
        let described: std::collections::BTreeSet<String> = OTHER_CODES.iter().map(|(code, ..)| code.to_string()).collect();
        assert_eq!(written, described);
    }
}
