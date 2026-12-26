//! A package's summary, made from the package's own files.
//!
//! A package is published from a folder: its entry file and the files the
//! entry imports by a relative path, which travel with it to the registry.
//! Its summary (what `corvid package publish` signs into the index, what
//! `corvid add` checks the project's package policy against and writes to
//! `Corvid.lock`, and what `corvid package verify-registry` compares) is
//! made by the loader every program is compiled with, from those files
//! alone:
//!
//! - at publish, from the package's folder on disk;
//! - at `corvid add` and `verify-registry`, from where the registry serves
//!   the package, which is where a program that imports it loads it from.
//!
//! A relative import is followed only to a file inside the package; one
//! that leaves the package's folder is refused, never looked for in the
//! consumer's project. It must carry its `hash:sha256:` pin, because a
//! program loads a package's files from the registry, and the loader
//! fetches nothing remote without a pin. A `corvid://` import inside a
//! package is refused: a program resolves it through its own `Corvid.lock`,
//! so what it reaches is chosen by each consumer, and no summary made where
//! the package is published could say it. An import that does not load
//! refuses the summary, never leaves it saying less than the package does.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};

use corvid_ast::{Decl, Effect, ImportDecl, ImportSource};
use corvid_resolve::ModuleSemanticSummary;
use corvid_types::{module_agent_effects, module_effect_registry};

use super::{
    paths_equivalent, requires_approval_trust, resolve_child_target, summarize_root, ImportTarget,
    ResolvedModule,
};
use crate::import_integrity::sha256_hex;

/// Where a package's files are read from to make its summary.
#[derive(Debug, Clone, Copy)]
pub(crate) enum PackageFiles<'a> {
    /// The package's folder, at publish: the path of its entry file.
    Folder(&'a Path),
    /// Where a registry serves the package: its entry artifact's URL. The
    /// package's other files are served beside it.
    Artifact(&'a str),
}

/// A package's summary and the files it was made from.
#[derive(Debug, Clone)]
pub(crate) struct PackageSummary {
    pub summary: ModuleSemanticSummary,
    /// The package's files other than its entry, each by its path from the
    /// entry's folder (with `/`), with the exact source that was summarised.
    pub files: Vec<(String, String)>,
    /// For an export that needs approval, an effect that makes it need
    /// one and the package file whose tool uses that effect.
    pub approval_reached_through: BTreeMap<String, (String, String)>,
}

/// The package's own folder or artifact base, against which a relative
/// import is held.
enum Boundary {
    Folder(PathBuf),
    Url(String),
}

impl Boundary {
    /// The package file `target` is, by its path from the entry's folder,
    /// or `None` when it is outside the package.
    fn member_name(&self, target: &ImportTarget) -> Option<String> {
        match (self, target) {
            (Boundary::Folder(root), ImportTarget::Local(path)) => {
                let path = std::fs::canonicalize(path).unwrap_or_else(|_| lexically_normal(path));
                let inside = path.strip_prefix(root).ok()?;
                Some(
                    inside
                        .components()
                        .map(|part| part.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/"),
                )
            }
            (Boundary::Url(base), ImportTarget::Remote { url, .. }) => {
                url.strip_prefix(base.as_str()).filter(|rest| !rest.is_empty()).map(str::to_string)
            }
            _ => None,
        }
    }
}

/// `path` with `.` and `..` worked out from its text, for a file that does
/// not exist and so cannot be canonicalised.
fn lexically_normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The summary of the package whose entry file holds `source`, made from
/// the package's own files (see the module documentation). `Err` names
/// what refused it: an import that leaves the package, an unpinned or
/// package import, or an import that did not load.
///
/// No `corvid.toml` is read, so a publisher's machine cannot make a
/// summary the registry's own check would not make again.
pub(crate) fn summarize_package(source: &str, files: PackageFiles<'_>) -> Result<PackageSummary, String> {
    let (root, boundary, entry_name) = match files {
        PackageFiles::Folder(entry) => {
            let entry = std::fs::canonicalize(entry)
                .map_err(|err| format!("cannot read the package's entry file `{}`: {err}", entry.display()))?;
            let folder = entry.parent().map(Path::to_path_buf).unwrap_or_default();
            let name = file_name(&entry.to_string_lossy());
            (ImportTarget::local(entry), Boundary::Folder(folder), name)
        }
        PackageFiles::Artifact(url) => {
            let base = url.rfind('/').map_or(String::new(), |slash| url[..=slash].to_string());
            (ImportTarget::remote(url.to_string()), Boundary::Url(base), file_name(url))
        }
    };

    // Each package file by its loader key, with its name in the package.
    let members: RefCell<HashMap<PathBuf, String>> =
        RefCell::new(HashMap::from([(root.key(), entry_name.clone())]));
    let refusals: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let admit = |parent: &ImportTarget, import: &ImportDecl| -> bool {
        let Some(importing) = members.borrow().get(&parent.key()).cloned() else {
            // A module the package imports by a pinned URL keeps its own
            // relative imports, which the loader pins and checks.
            return true;
        };
        let refuse = |reason: String| {
            refusals.borrow_mut().push(reason);
            false
        };
        match import.source {
            ImportSource::PackageCorvid => refuse(format!(
                "the package's file `{importing}` imports `{}`, and a package cannot import another package yet: \
                 a program finds `{}` through its own Corvid.lock, so what it does is chosen by each project \
                 that installs this package, and its summary cannot be made where the package is published. \
                 Copy what the package needs from it into the package's own files",
                import.module, import.module
            )),
            ImportSource::Corvid if !import.module.starts_with("std:") => {
                let Ok(child) = resolve_child_target(parent, import, None) else {
                    return true; // the loader reports it
                };
                let Some(name) = boundary.member_name(&child.target) else {
                    return refuse(format!(
                        "the package's file `{importing}` imports `{}`, which is outside the package's folder. \
                         A package carries only the files in the folder of its entry file `{entry_name}`; \
                         move `{}` into that folder and import it from there",
                        import.module, import.module
                    ));
                };
                if import.content_hash.is_none() {
                    let pin = match &child.target {
                        ImportTarget::Local(path) => std::fs::read(path)
                            .map(|bytes| format!("hash:sha256:{}", sha256_hex(&bytes)))
                            .unwrap_or_else(|_| "hash:sha256:<digest>".to_string()),
                        _ => "hash:sha256:<digest>".to_string(),
                    };
                    return refuse(format!(
                        "the package's file `{importing}` imports `{}` with no pin. A program loads a package's \
                         files from its registry, and fetches nothing from there unpinned; write \
                         `import \"{}\" {pin}`, keeping its `as` or `use` after the pin",
                        import.module, import.module
                    ));
                }
                let key = match &child.target {
                    ImportTarget::Local(path) => std::fs::canonicalize(path).unwrap_or_else(|_| path.clone()),
                    other => other.key(),
                };
                members.borrow_mut().insert(key, name);
                true
            }
            _ => true,
        }
    };

    let summarised = summarize_root(source, &root, None, Some(&admit), None)?;
    let refusals = refusals.into_inner();
    if !refusals.is_empty() {
        return Err(refusals.join("; "));
    }
    let members = members.into_inner();
    let named = |text: String| {
        members.iter().fold(text, |text, (key, name)| text.replace(&key.display().to_string(), &format!("`{name}`")))
    };
    if !summarised.load_errors.is_empty() {
        let problems = summarised
            .load_errors
            .into_iter()
            .flat_map(crate::pipeline::module_load_error_diagnostics)
            .map(|diagnostic| match diagnostic.hint {
                Some(hint) => format!("{} ({hint})", diagnostic.message),
                None => diagnostic.message,
            })
            .map(named)
            .collect::<Vec<_>>();
        return Err(format!("the package's files did not all load: {}", problems.join("; ")));
    }

    // The package's own modules, by name, the entry first.
    let all_modules = &summarised.modules.all_modules;
    let mut package_modules: Vec<(String, &ResolvedModule)> = vec![(entry_name, &summarised.module)];
    let mut files = Vec::new();
    for (key, name) in &members {
        if *key == root.key() {
            continue;
        }
        if let Some((_, module)) = all_modules.iter().find(|(path, _)| paths_equivalent(path, key)) {
            files.push((name.clone(), module.source.as_ref().clone()));
            package_modules.push((name.clone(), module));
        }
    }
    files.sort();
    package_modules[1..].sort_by(|a, b| a.0.cmp(&b.0));

    let approval_reached_through =
        approval_origins(&summarised.summary, &summarised.module, all_modules, &package_modules);
    Ok(PackageSummary { summary: summarised.summary, files, approval_reached_through })
}

/// For each export that needs approval, an effect it reaches that needs a
/// person, and the first package file with a tool that uses that effect.
fn approval_origins(
    summary: &ModuleSemanticSummary,
    entry: &ResolvedModule,
    all_modules: &HashMap<PathBuf, ResolvedModule>,
    package_modules: &[(String, &ResolvedModule)],
) -> BTreeMap<String, (String, String)> {
    // Each package file's tools' effects that need a person.
    let mut needing_a_person: Vec<(String, Vec<String>)> = Vec::new();
    for (name, module) in package_modules {
        let registry = module_effect_registry(module, all_modules, None);
        let mut effects = Vec::new();
        for decl in &module.file.decls {
            let Decl::Tool(tool) = decl else { continue };
            if matches!(tool.effect, Effect::Dangerous) {
                effects.push("dangerous".to_string());
            }
            for effect in &tool.effect_row.effects {
                let needs = registry
                    .get(&effect.name.name)
                    .and_then(|profile| profile.dimensions.get("trust"))
                    .is_some_and(requires_approval_trust);
                if needs {
                    effects.push(effect.name.name.clone());
                }
            }
        }
        needing_a_person.push((name.clone(), effects));
    }

    let mut origins = BTreeMap::new();
    for agent in module_agent_effects(entry, all_modules, None) {
        if !summary.exports.get(&agent.agent_name).is_some_and(|export| export.approval_required) {
            continue;
        }
        let found = needing_a_person.iter().find_map(|(file, effects)| {
            effects
                .iter()
                .find(|effect| agent.composed.effect_names.contains(effect))
                .map(|effect| (effect.clone(), file.clone()))
        });
        if let Some(found) = found {
            origins.insert(agent.agent_name, found);
        }
    }
    origins
}

fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}
