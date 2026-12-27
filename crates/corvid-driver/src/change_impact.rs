//! What a change does to the application (compiler questions for coding
//! AIs, CQ-3): each declaration it changes, adds or removes, every use of
//! each in every tier, and what the change does to the published contract.
//!
//! The comparison is between two versions of the same project: the base
//! (for `corvid mcp serve`, the last commit) and the working tree. The
//! base is read through a function, so this module knows nothing of git.
//!
//! - **What changed** compares each declaration's written text
//!   ([`crate::declaration_text`]) by its kind and name. It needs only a
//!   parse, so it answers even when the change stops the program
//!   compiling, which is when it matters most.
//! - **Who is affected** is [`crate::callers::callers_of`] in the working
//!   tree: every call, form, button, route and assistant exposure. It
//!   resolves names without type-checking, so a caller the change broke
//!   is still found.
//! - **What a client sees** is the contract diff
//!   ([`corvid_abi::action_changes`]), when both versions compile.

use std::path::{Path, PathBuf};

use corvid_ast::Decl;

use crate::callers::{callers_of, Caller};

/// How a declaration changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Changed,
    Added,
    Removed,
}

/// One declaration the change touches, and every use of it now.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ChangedDeclaration {
    /// `action move_card`, `type Card`, `agent triage`.
    pub declaration: String,
    pub change: Change,
    pub file: PathBuf,
    /// Every use in the working tree. A removed declaration has none it
    /// can resolve: a use left behind is an `undefined name` in `check()`.
    pub callers: Vec<Caller>,
}

/// The contract diff, or why there is none.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "compared", rename_all = "snake_case")]
pub enum ContractComparison {
    /// Both versions compile: each action change, breaking ones first.
    Yes { changes: Vec<corvid_abi::action_changes::ActionChange> },
    /// One version does not compile, so it has no contract.
    No { reason: String },
}

/// What the change does to the application.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Impact {
    pub changed: Vec<ChangedDeclaration>,
    pub contract: ContractComparison,
}

/// The impact of the working tree's changes against the base, for the
/// project whose entry is `entry`. `files` are the `.cor` files to
/// compare (the entry and every changed module). `base` returns a file's
/// text in the base, or `None` when it is not there (a new file).
pub fn impact_of_change(entry: &Path, files: &[PathBuf], base: &dyn Fn(&Path) -> Option<String>) -> Result<Impact, String> {
    let entry_source = std::fs::read_to_string(entry).map_err(|e| format!("read `{}`: {e}", entry.display()))?;
    let mut changed = Vec::new();
    let mut seen = Vec::new();
    for file in std::iter::once(entry).chain(files.iter().map(PathBuf::as_path)) {
        if seen.iter().any(|done: &PathBuf| done == file) {
            continue;
        }
        seen.push(file.to_path_buf());
        let now = std::fs::read_to_string(file).unwrap_or_default();
        let before = base(file).unwrap_or_default();
        for (label, change) in declaration_changes(&before, &now) {
            // `mock ai.lookup` is answered with the uses of `lookup`: the
            // calls the mock stands in for under test.
            let written = label.rsplit(' ').next().unwrap_or(&label);
            let name = written.rsplit('.').next().unwrap_or(written).to_string();
            let callers = match change {
                Change::Removed => Vec::new(),
                _ => callers_of(&entry_source, entry, &name).unwrap_or_default(),
            };
            changed.push(ChangedDeclaration { declaration: label, change, file: file.to_path_buf(), callers });
        }
    }
    Ok(Impact { changed, contract: compare_contracts(entry, &entry_source, base) })
}

/// Each declaration of `before` or `now` whose text differs, by label.
fn declaration_changes(before: &str, now: &str) -> Vec<(String, Change)> {
    let before = labelled_texts(before);
    let now = labelled_texts(now);
    let mut changes = Vec::new();
    for (label, text) in &now {
        match before.iter().find(|(old, _)| old == label) {
            None => changes.push((label.clone(), Change::Added)),
            Some((_, old)) if old != text => changes.push((label.clone(), Change::Changed)),
            Some(_) => {}
        }
    }
    for (label, _) in &before {
        if !now.iter().any(|(new, _)| new == label) {
            changes.push((label.clone(), Change::Removed));
        }
    }
    changes
}

/// Each named declaration of `source` with its written text. A source
/// that does not lex has none.
fn labelled_texts(source: &str) -> Vec<(String, String)> {
    let Ok(tokens) = corvid_syntax::lex(source) else {
        return Vec::new();
    };
    let (file, _) = corvid_syntax::parse_file(&tokens);
    let texts = crate::declaration_text::declaration_texts(source, &file);
    file.decls
        .iter()
        .zip(texts)
        .filter_map(|(decl, text)| label(decl).map(|label| (label, text.to_string())))
        .collect()
}

/// `action move_card`, `type Card`, `mock ai.lookup`: the kind as
/// written, then the name (a mock's, its target as written).
fn label(decl: &Decl) -> Option<String> {
    if let Decl::Mock(mock) = decl {
        return Some(format!("mock {}", mock.written_target()));
    }
    let name = corvid_resolve::decl_name(decl)?;
    let kind = match decl {
        Decl::Agent(agent) if agent.action.is_some() => "action".to_string(),
        other => corvid_resolve::decl_kind_name(other),
    };
    Some(format!("{kind} {name}"))
}

/// The contract diff from the base to the working tree. The base's
/// imported modules are read from the base too.
fn compare_contracts(entry: &Path, entry_source: &str, base: &dyn Fn(&Path) -> Option<String>) -> ContractComparison {
    let config = crate::load_corvid_config_for(entry);
    let path = entry.display().to_string();
    let Some(base_source) = base(entry) else {
        return ContractComparison::No { reason: format!("`{}` is not in the base", entry.display()) };
    };
    let open_base = |file: &Path| base(file).map(String::into_bytes);
    let before = crate::pipeline::compile_to_application_contract_with_sources(&base_source, &path, "", config.as_ref(), &open_base, &|_| {}).map(|(contract, _)| contract);
    let now = crate::compile_to_application_contract_with_config(entry_source, &path, "", config.as_ref());
    match (before, now) {
        (Ok(before), Ok(now)) => ContractComparison::Yes { changes: corvid_abi::action_changes::action_changes(&before, &now) },
        (_, Err(diagnostics)) => ContractComparison::No {
            reason: format!("the working tree does not compile ({} diagnostic(s)); `check()` lists them", diagnostics.len()),
        },
        (Err(diagnostics), _) => ContractComparison::No {
            reason: format!("the base does not compile ({} diagnostic(s)), so it has no contract to compare", diagnostics.len()),
        },
    }
}
