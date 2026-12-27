//! The pins `corvid package publish` writes into a package's own imports.
//!
//! An author writes `import "./helpers"` between the files of a package,
//! as between any two files of a project. A program loads a published
//! package's files from its registry, and the loader fetches nothing from
//! there without a `hash:sha256:` pin, so the published copy of each
//! package file carries a pin on each import of another package file: the
//! digest of that file exactly as it is published, its own pins included.
//!
//! The pins chain from the entry file, whose digest the registry index
//! carries under the publisher's signature, to every file the package
//! holds. Changing any published file after publishing changes its digest,
//! and the file that imports it, or the index, then refuses it.
//!
//! The author's source is never changed. A pin the author wrote is kept
//! when it is the digest of the file it names, as published or as the
//! author wrote it (it is then brought to the published digest); any other
//! pin is kept as written, and the loader refuses the mismatch.
//!
//! An import this module does not pin (a file outside the package's
//! folder, a file that cannot be read, an import cycle) is left for the
//! package's summary to refuse, with the reason
//! ([`super::package_files`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use corvid_ast::ImportSource;
use corvid_syntax::{lex, parse_file, TokKind};

use super::{corvid_imports, resolve_child_target, ImportTarget};
use crate::import_integrity::sha256_hex;

/// A package's files as they are published.
#[derive(Debug, Default)]
pub(super) struct PinnedFiles {
    /// Each package file reached from the entry, by its canonical path,
    /// with its own imports pinned.
    pub sources: HashMap<PathBuf, String>,
    /// One line for each pin written, naming the file and the import.
    pub written: Vec<String>,
}

/// The files of the package whose entry file is `entry` (canonical), held
/// to `folder` (the entry's canonical folder), as they are published.
pub(super) fn pin_package_files(entry: &Path, folder: &Path) -> PinnedFiles {
    let mut pinned = PinnedFiles::default();
    let mut walking = Vec::new();
    pin_file(entry, folder, &mut walking, &mut pinned);
    pinned
}

/// The published source of the package file at `path`, after the files it
/// imports. `None` when it cannot be read.
fn pin_file(path: &Path, folder: &Path, walking: &mut Vec<PathBuf>, pinned: &mut PinnedFiles) -> Option<String> {
    if let Some(done) = pinned.sources.get(path) {
        return Some(done.clone());
    }
    let source = std::fs::read_to_string(path).ok()?;
    // A file that does not lex or parse is published as written; the
    // summary reports it.
    let Ok(tokens) = lex(&source) else {
        pinned.sources.insert(path.to_path_buf(), source.clone());
        return Some(source);
    };
    let (file, _) = parse_file(&tokens);
    let name = member_name(path, folder);
    walking.push(path.to_path_buf());

    // (start, end, text) replacements in `source`.
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for import in corvid_imports(&file) {
        if !matches!(import.source, ImportSource::Corvid) || import.module.starts_with("std:") {
            continue;
        }
        let Ok(child) = resolve_child_target(&ImportTarget::local(path.to_path_buf()), import, None) else {
            continue;
        };
        let ImportTarget::Local(child_path) = child.target else { continue };
        let Ok(child_path) = std::fs::canonicalize(&child_path) else { continue };
        if !child_path.starts_with(folder) || walking.contains(&child_path) {
            continue;
        }
        let Some(published) = pin_file(&child_path, folder, walking, pinned) else { continue };
        let digest = sha256_hex(published.as_bytes());
        match &import.content_hash {
            None => {
                // Right after the import's path, before its `as` or `use`.
                let Some(path_end) = tokens
                    .iter()
                    .find(|token| token.span.start >= import.span.start && matches!(token.kind, TokKind::StringLit(_)))
                    .map(|token| token.span.end)
                else {
                    continue;
                };
                edits.push((path_end, path_end, format!(" hash:sha256:{digest}")));
                pinned.written.push(format!("`{name}`: `import \"{}\"` pinned to sha256:{digest}", import.module));
            }
            Some(pin) if pin.hex == digest => {}
            Some(pin) => {
                let as_written = std::fs::read(&child_path).map(|bytes| sha256_hex(&bytes)).ok();
                if as_written.as_deref() != Some(pin.hex.as_str()) {
                    continue; // the loader refuses the mismatch
                }
                let decl = &source[import.span.start..import.span.end.min(source.len())];
                if let Some(at) = decl.find(&pin.hex) {
                    let start = import.span.start + at;
                    edits.push((start, start + pin.hex.len(), digest.clone()));
                    pinned.written.push(format!(
                        "`{name}`: `import \"{}\"` pinned to sha256:{digest}, the file as published",
                        import.module
                    ));
                }
            }
        }
    }
    walking.pop();

    let mut published = source;
    edits.sort_by(|a, b| b.0.cmp(&a.0));
    for (start, end, text) in edits {
        published.replace_range(start..end, &text);
    }
    pinned.sources.insert(path.to_path_buf(), published.clone());
    Some(published)
}

/// `path`'s name in the package, from the entry's folder, with `/`.
fn member_name(path: &Path, folder: &Path) -> String {
    name_in_folder(path, folder).unwrap_or_else(|| path.display().to_string())
}

/// The name of the file at `path` (canonical) in the package whose folder
/// is `folder`: its path from there, with `/`. `None` when it is outside.
pub(super) fn name_in_folder(path: &Path, folder: &Path) -> Option<String> {
    let inside = path.strip_prefix(folder).ok()?;
    Some(
        inside
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
    )
}
