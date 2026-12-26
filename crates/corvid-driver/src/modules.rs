//! Driver-side loader for cross-file `.cor` imports.
//!
//! Given a root file + its path, this module walks the graph of
//! Corvid imports, parses and resolves each imported file, and
//! populates a [`ModuleResolution`] that downstream passes (the
//! type checker, in step 2c) will consult when looking up
//! `alias.Name` qualified references.
//!
//! Three passes, each with its own job:
//!
//! 1. **Collect** (`dfs_collect`) — DFS from the root, follow every
//!    Corvid import, read + parse each reachable `.cor` file.
//!    Cycle detection lives here via the classic three-color DFS:
//!    a path on the currently-processing stack that shows up as a
//!    child is a cycle.
//! 2. **Resolve** — call the existing per-file `resolve(&file)` on
//!    every loaded file. No changes to the single-file resolver.
//! 3. **Package** — build the `ModuleResolution` by pairing each
//!    alias in the ROOT file's imports with the matching loaded +
//!    resolved module, and collecting that module's public exports.
//!
//! Note the scope: only the ROOT file's direct imports populate
//! the alias→module map. Transitive imports are loaded (so cycle
//! detection across the whole graph is correct and so the checker
//! can eventually follow through type chains), but they're not
//! themselves exposed under the root's alias namespace. That
//! matches every language's import semantics — `import b; b.foo`
//! works, `b.c.bar` via transitive `b imports c` does not.
//!
//! Errors are collected rather than short-circuiting: we process
//! as much of the graph as possible so the user sees every
//! problem in a single pass.

use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(test)]
use crate::import_integrity::sha256_hex;
use crate::package_lock::{load_package_lock_for, PackageLockFile};
use anyhow::{anyhow, Context, Result};
use corvid_ast::{
    AgentAttribute, Decl, DimensionValue, Effect, EffectRef, File, ImportContentHash,
    ImportSource, TypeRef,
};
use corvid_resolve::{
    collect_public_exports, imported_variants, remote_import_path, remote_import_url, resolve, resolve_import_path, resolve_with_imported_variants,
    AgentSemanticSummary, ExportSemanticSummary, ImportedUseTarget, ModuleImports, ModuleResolution,
    ModuleSemanticSummary, Resolved, ResolvedModule,
};
use corvid_syntax::{lex, parse_file, LexError, ParseError};
use corvid_types::{
    module_agent_effects, module_effect_registry, record_imported_method_calls, typecheck_with_config,
    typecheck_with_config_and_modules,
};
use url::Url;

/// Error surfaced while loading / parsing / resolving a module
/// imported from another `.cor` file. Collected rather than
/// returned per-error so the driver can surface every problem in
/// a single pass.
#[derive(Debug, Clone)]
pub enum ModuleLoadError {
    /// The imported path does not exist on disk.
    FileNotFound {
        importing_file: PathBuf,
        requested: String,
        resolved: PathBuf,
    },
    /// Reading the file from disk failed for a non-"not-found"
    /// reason (permissions, IO, etc).
    ReadError {
        path: PathBuf,
        message: String,
    },
    /// Lexing the imported file produced errors.
    LexError {
        source: Arc<String>,
        path: PathBuf,
        errors: Vec<LexError>,
    },
    /// Parsing the imported file produced errors.
    ParseErrors {
        source: Arc<String>,
        path: PathBuf,
        errors: Vec<ParseError>,
    },
    /// A pinned import read successfully, but its bytes do not match
    /// the import's declared SHA-256 digest.
    HashMismatch {
        importing_file: PathBuf,
        requested: String,
        resolved: PathBuf,
        expected: String,
        actual: String,
    },
    /// A remote import was presented to the loader without a content
    /// hash. The parser rejects this in normal source files; the
    /// loader keeps the invariant for programmatically constructed ASTs.
    RemoteImportMissingHash {
        importing_file: PathBuf,
        requested: String,
        url: String,
    },
    /// Fetching a remote Corvid import failed before hash verification.
    RemoteFetchError {
        importing_file: PathBuf,
        requested: String,
        url: String,
        message: String,
    },
    /// A package import needs `Corvid.lock`, but no lockfile was found
    /// by walking up from the root source file.
    PackageLockMissing {
        importing_file: PathBuf,
        requested: String,
    },
    /// The lockfile existed but could not be read or parsed.
    PackageLockError {
        importing_file: PathBuf,
        requested: String,
        message: String,
    },
    /// A `corvid://...` import was not present in `Corvid.lock`.
    PackageNotLocked {
        importing_file: PathBuf,
        requested: String,
        lockfile: Option<PathBuf>,
    },
    /// A cycle was detected in the import graph. `cycle` carries
    /// the sequence of paths from the root of the cycle back to
    /// itself (so `A -> B -> C -> A` is three entries).
    Cycle { cycle: Vec<PathBuf> },
    /// A relative or package import in a source compiled with no file.
    /// Such an import is found from the folder of the importing file
    /// (a package's through the `Corvid.lock` there), so with no file
    /// there is nowhere to look. A `std:` import needs no file.
    ImportNeedsAFile { requested: String },
    /// `import python "../..."` names a file outside the project, or one a
    /// module that is not part of the project asks for.
    PythonFileOutsideProject { requested: String, resolved: PathBuf, project: PathBuf },
}

/// The path a source compiled with no file is checked at. It is empty,
/// so it has no folder: no `corvid.toml`, `Corvid.lock` or model file is
/// looked for beside it, a `std:` import resolves from the standard
/// library bundled with the compiler, and a relative import is refused
/// with [`ModuleLoadError::ImportNeedsAFile`].
pub(crate) fn no_file() -> &'static Path {
    Path::new("")
}

#[derive(Debug, Clone)]
pub struct NamedModuleSemanticSummary {
    pub import: String,
    pub path: PathBuf,
    pub content_hash: Option<ImportContentHash>,
    pub summary: ModuleSemanticSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ImportTarget {
    Standard(&'static str),
    Local(PathBuf),
    Remote { url: String, key: PathBuf },
    /// A root source compiled with no file (see [`no_file`]).
    NoFile,
}

#[derive(Debug, Clone)]
struct ResolvedImportTarget {
    target: ImportTarget,
    content_hash: Option<ImportContentHash>,
}

impl ImportTarget {
    fn local(path: PathBuf) -> Self {
        Self::Local(path)
    }

    fn remote(url: String) -> Self {
        Self::Remote {
            key: remote_import_path(&url),
            url,
        }
    }

    fn key(&self) -> PathBuf {
        match self {
            Self::Standard(name) => Path::new("<corvid:std>").join(name),
            Self::Local(path) => path.clone(),
            Self::Remote { key, .. } => key.clone(),
            Self::NoFile => PathBuf::from("<source with no file>"),
        }
    }

}

pub fn inspect_import_semantics(root_path: &Path) -> Result<Vec<NamedModuleSemanticSummary>> {
    let source = std::fs::read_to_string(root_path)
        .with_context(|| format!("cannot read `{}`", root_path.display()))?;
    let tokens = lex(&source).map_err(|errors| anyhow!("lex errors: {errors:?}"))?;
    let (root_file, parse_errors) = parse_file(&tokens);
    if !parse_errors.is_empty() {
        return Err(anyhow!("parse errors: {parse_errors:?}"));
    }
    let (mut resolution, errors) = build_module_resolution(&root_file, root_path);
    if !errors.is_empty() {
        return Err(anyhow!("module load errors: {errors:?}"));
    }
    // What each module's method calls reach, as the checker records it
    // before it checks the root file, with the same configuration.
    let config = crate::project_config_for(root_path)?.map(|(_, config)| config);
    record_imported_method_calls(&mut resolution, config.as_ref());
    let mut out = corvid_imports(&root_file)
        .filter_map(|import| {
            resolution
                .root_imports
                .get(&import.module)
                .map(|module| NamedModuleSemanticSummary {
                    import: import.module.clone(),
                    path: module.path.clone(),
                    content_hash: import.content_hash.clone(),
                    summary: build_semantic_summary(module, &resolution.all_modules, config.as_ref()),
                })
        })
        .collect::<Vec<_>>();
    out.sort_by(|a, b| a.import.cmp(&b.import));
    Ok(out)
}

/// The summary of the file at `path` as a module someone imports: what
/// `corvid audit` reports for a project's root file. Its imports are
/// found from its folder, with the `corvid.toml` found there.
pub fn summarize_module_file(path: &Path) -> Result<ModuleSemanticSummary> {
    let source = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read `{}`", path.display()))?;
    let config = crate::project_config_for(path)?.map(|(_, config)| config);
    let package_lock = load_package_lock_for(path).ok().flatten();
    summarize_root(&source, &root_target(path), package_lock.as_ref(), None, config.as_ref(), &|_| None)
        .map(|summarised| summarised.summary)
        .map_err(|message| anyhow!("semantic summary failed for `{}`: {message}", path.display()))
}

mod package_files;
mod package_pins;
pub(crate) use package_files::{artifact_folder, summarize_package, PackageFiles, PackageSummary};

pub fn render_import_semantic_summaries(summaries: &[NamedModuleSemanticSummary]) -> String {
    if summaries.is_empty() {
        return "No Corvid imports found.\n".to_string();
    }
    let mut out = String::new();
    for module in summaries {
        out.push_str(&format!(
            "import {}{} -> {}\n",
            module.import,
            module
                .content_hash
                .as_ref()
                .map(|hash| format!(" hash:{}:{}", hash.algorithm, hash.hex))
                .unwrap_or_default(),
            module.path.display()
        ));
        if module.summary.exports.is_empty() {
            out.push_str("  exports: none\n");
            continue;
        }
        for export in module.summary.exports.values() {
            out.push_str(&format!("  - {} ({:?})", export.name, export.kind));
            let mut flags = Vec::new();
            if export.deterministic {
                flags.push("deterministic".to_string());
            }
            if export.replayable {
                flags.push("replayable".to_string());
            }
            if export.approval_required {
                flags.push("approval_required".to_string());
            }
            if export.grounded_source {
                flags.push("grounded_source".to_string());
            }
            if export.grounded_return {
                flags.push("grounded_return".to_string());
            }
            if !export.effect_names.is_empty() {
                flags.push(format!("effects=[{}]", export.effect_names.join(", ")));
            }
            if let Some(agent) = module.summary.agents.get(&export.name) {
                if let Some(cost) = &agent.cost {
                    flags.push(format!("cost={}", format_dimension_value(cost)));
                }
                if !agent.violations.is_empty() {
                    flags.push(format!("violations={}", agent.violations.len()));
                }
            }
            if !flags.is_empty() {
                out.push_str(&format!(" [{}]", flags.join(", ")));
            }
            out.push('\n');
        }
    }
    out
}

/// Build a [`ModuleResolution`] for a root file located at
/// `root_path`. Returns the resolution (possibly partial) alongside
/// every error encountered.
pub fn build_module_resolution(
    root_file: &File,
    root_path: &Path,
) -> (ModuleResolution, Vec<ModuleLoadError>) {
    let (modules, errors, _) = resolve_module_graph(root_file, root_path, &|_| None);
    (modules, errors)
}

/// Resolves the file at `path` as the root of a compilation: as
/// [`corvid_resolve::resolve`] does, with the variants of every sum type
/// the file imports with `use` in scope. Only the files those imports
/// name are read and parsed for it; the whole module graph is loaded
/// later, by the type checker, which also reports a module that cannot
/// be read.
pub fn resolve_at_path(file: &File, path: &Path, open_source: &dyn Fn(&Path) -> Option<Vec<u8>>) -> Resolved {
    if !corvid_imports(file).any(|import| !import.use_items.is_empty()) {
        return resolve(file);
    }
    let target = root_target(path);
    let package_lock = load_package_lock_for(path).ok().flatten();
    let variants = imported_variants(file, &|import| {
        let child = resolve_child_target(&target, import, package_lock.as_ref()).ok()?;
        let buffer = match &child.target {
            ImportTarget::Local(path) => open_source(path),
            _ => None,
        };
        let bytes = buffer.map(Ok).unwrap_or_else(|| {
            load_target_bytes(&target, &child.target, &import.module, child.content_hash.as_ref(), None)
        });
        let source = String::from_utf8(bytes.ok()?).ok()?;
        Some(parse_file(&lex(&source).ok()?).0)
    });
    resolve_with_imported_variants(file, &variants)
}

/// What a root file at `path` is, for resolving its imports against.
fn root_target(path: &Path) -> ImportTarget {
    if path == no_file() {
        return ImportTarget::NoFile;
    }
    // A remote module checked on its own (each imported module is) resolves
    // its imports against its URL, where its own files are served.
    if let Some(url) = remote_import_url(path) {
        return ImportTarget::remote(url);
    }
    crate::scaffold::BUNDLED_STD
        .iter()
        .find(|(name, _)| path == Path::new("<corvid:std>").join(name))
        .map_or_else(|| ImportTarget::local(canonicalize_or_input(path)), |(name, _)| ImportTarget::Standard(name))
}

struct LoadedModule {
    /// Where it was loaded from, which its own imports resolve against.
    target: ImportTarget,
    file: File,
    source: Arc<String>,
    ordinal: usize,
    digest: [u8; 32],
}

pub(crate) fn resolve_module_graph(root_file: &File, root_path: &Path, open_source: &dyn Fn(&Path) -> Option<Vec<u8>>)
    -> (ModuleResolution, Vec<ModuleLoadError>, [u8; 32])
{
    resolve_module_graph_in_program(root_file, root_path, root_path, open_source)
}

/// As [`resolve_module_graph`], for a module of the program whose root file
/// is `program_root`: the module's imports resolve against the module, and
/// a package it reaches is found through the program's `Corvid.lock` and
/// read from the program's package cache. A remote module has no folder of
/// its own to find a lock in.
pub(crate) fn resolve_module_graph_in_program(
    root_file: &File,
    root_path: &Path,
    program_root: &Path,
    open_source: &dyn Fn(&Path) -> Option<Vec<u8>>,
) -> (ModuleResolution, Vec<ModuleLoadError>, [u8; 32]) {
    let root_target = root_target(root_path);
    let mut errors = Vec::new();
    let package_lock = match load_package_lock_for(program_root) {
        Ok(lock) => lock,
        Err(message) => {
            errors.push(ModuleLoadError::PackageLockError {
                importing_file: root_target.key(),
                requested: "Corvid.lock".to_string(),
                message,
            });
            None
        }
    };
    let (modules, more, fingerprint) =
        load_module_graph(root_file, &root_target, package_lock.as_ref(), None, open_source);
    errors.extend(more);
    (modules, errors, fingerprint)
}

/// Decides, before an import is followed, whether the loader follows it:
/// given the module that imports and its import. A package's summary
/// uses it to keep the walk inside the package's own files
/// ([`package_files`]). It records its own reason for an import it turns
/// away.
type AdmitImport<'a> = dyn Fn(&ImportTarget, &corvid_ast::ImportDecl) -> bool + 'a;

/// The module graph reached from `root_file`, loaded from `root_target`.
/// Every way of loading a program's modules comes through here.
fn load_module_graph(
    root_file: &File,
    root_target: &ImportTarget,
    package_lock: Option<&PackageLockFile>,
    admit: Option<&AdmitImport<'_>>,
    open_source: &dyn Fn(&Path) -> Option<Vec<u8>>,
) -> (ModuleResolution, Vec<ModuleLoadError>, [u8; 32]) {
    let mut fingerprint = Sha256::new();
    let mut loaded: HashMap<PathBuf, LoadedModule> = HashMap::new();
    let mut in_progress: Vec<PathBuf> = Vec::new();
    let mut errors: Vec<ModuleLoadError> = Vec::new();

    // Pass 1: DFS over the import graph. The root file is already
    // parsed; we DFS into its children.
    in_progress.push(root_target.key());
    for import in corvid_imports(root_file) {
        if admit.is_some_and(|admit| !admit(root_target, import)) {
            continue;
        }
        match resolve_child_target(root_target, import, package_lock) {
            Ok(child) => dfs_collect(
                root_target,
                child.target,
                &import.module,
                child.content_hash.as_ref(),
                package_lock,
                admit,
                &mut loaded,
                open_source,
                &mut fingerprint,
                &mut in_progress,
                &mut errors,
            ),
            Err(error) => errors.push(error),
        }
    }
    in_progress.pop();

    // Pass 2: resolve each loaded file with the existing per-file
    // resolver. Errors in resolution surface through `Resolved::errors`
    // on each module, not this function's error list — single-file
    // resolution errors are the `corvid-resolve` crate's concern.
    // A module that imports a sum type with `use` has that type's
    // variants in scope, read from the parsed file that declares it.
    let mut resolved_map: HashMap<PathBuf, Arc<Resolved>> = HashMap::new();
    for (path, module) in &loaded {
        let variants = imported_variants(&module.file, &|import| {
            let child = resolve_child_target(&module.target, import, package_lock).ok()?.target.key();
            loaded.iter().find(|(loaded_path, _)| paths_equivalent(loaded_path, &child)).map(|(_, found)| found.file.clone())
        });
        resolved_map.insert(path.clone(), Arc::new(resolve_with_imported_variants(&module.file, &variants)));
    }

    // Pass 3: package. Only the root's direct imports become
    // entries in the alias map; transitive imports are loaded
    // (for cycle detection + type-through resolution) but not
    // exposed under the root's alias namespace.
    let mut all_modules = HashMap::new();
    for (path, module) in &loaded {
        let LoadedModule { file, source, .. } = module;
        let Some(resolved) = resolved_map.get(path) else {
            continue;
        };
        let exports = collect_public_exports(file, resolved);
        all_modules.insert(
            path.clone(),
            ResolvedModule {
                source: source.clone(),
                path: path.clone(),
                resolved: resolved.clone(),
                file: Arc::new(file.clone()),
                exports,
                imports: Default::default(),
                method_calls: None,
            },
        );
    }
    // Each module's own imports, by the function that maps the root's, so
    // a call one module makes into another can be followed.
    let module_imports: Vec<(PathBuf, ModuleImports)> = loaded
        .iter()
        .map(|(path, module)| {
            let (aliases, uses, _) =
                import_maps(&module.target, &module.file, package_lock, &loaded, &all_modules);
            (path.clone(), module_imports_of(&aliases, uses))
        })
        .collect();
    for (path, imports) in module_imports {
        if let Some(module) = all_modules.get_mut(&path) {
            module.imports = imports;
        }
    }

    let (modules, imported_uses, root_imports) =
        import_maps(root_target, root_file, package_lock, &loaded, &all_modules);

    (
        ModuleResolution {
            modules,
            imported_uses,
            root_imports,
            all_modules,
        },
        errors,
        fingerprint.finalize().into(),
    )
}

/// What `module` says it does at its public boundary: each export's
/// declared effects and flags, and what each exported agent reaches.
///
/// The agents' part is the checker's own analysis
/// ([`corvid_types::module_agent_effects`], the one `import ... requires`
/// is checked against), so it follows a call written as a method and a
/// call into a module this one imports. `all_modules` must have every
/// module's method calls recorded
/// ([`corvid_types::record_imported_method_calls`]); a module without them
/// would be summarised as doing less than it does.
fn build_semantic_summary(
    module: &ResolvedModule,
    all_modules: &HashMap<PathBuf, ResolvedModule>,
    config: Option<&corvid_types::CorvidConfig>,
) -> ModuleSemanticSummary {
    let file = module.file.as_ref();
    let exports = &module.exports;
    let registry = module_effect_registry(module, all_modules, config);
    let mut agent_summaries = std::collections::BTreeMap::new();
    for summary in module_agent_effects(module, all_modules, config) {
        if !exports.contains_key(&summary.agent_name) {
            continue;
        }
        let mut dimensions = std::collections::BTreeMap::new();
        for (name, value) in &summary.composed.dimensions {
            dimensions.insert(name.clone(), value.clone());
        }
        let (deterministic, replayable, grounded_return) =
            agent_flags(file, &summary.agent_name);
        let approval_required = summary
            .composed
            .dimensions
            .get("trust")
            .is_some_and(requires_approval_trust);
        let cost = summary.composed.dimensions.get("cost").cloned();
        agent_summaries.insert(
            summary.agent_name.clone(),
            AgentSemanticSummary {
                name: summary.agent_name,
                deterministic,
                replayable,
                composed_dimensions: dimensions,
                violations: summary
                    .violations
                    .iter()
                    .map(|violation| violation.to_string())
                    .collect(),
                cost,
                approval_required,
                grounded_return,
            },
        );
    }

    let mut export_summaries = std::collections::BTreeMap::new();
    for (name, export) in exports {
        if let Some(decl) = public_decl(file, name) {
            let effect_names = declared_effect_names(decl);
            let (deterministic, replayable, grounded_return) = match decl {
                Decl::Agent(agent) => (
                    AgentAttribute::is_deterministic(&agent.attributes),
                    AgentAttribute::is_replayable(&agent.attributes),
                    is_grounded_type(&agent.return_ty),
                ),
                _ => (false, false, false),
            };
            let profile = registry.compose(
                &effect_names
                    .iter()
                    .map(|effect| effect.as_str())
                    .collect::<Vec<_>>(),
            );
            let approval_required = match decl {
                Decl::Tool(tool) => {
                    matches!(tool.effect, Effect::Dangerous)
                        || profile
                            .dimensions
                            .get("trust")
                            .is_some_and(requires_approval_trust)
                }
                Decl::Agent(_) => agent_summaries
                    .get(name)
                    .is_some_and(|summary| summary.approval_required),
                _ => false,
            };
            let grounded_source = effect_names
                .iter()
                .any(|effect| effect == "retrieval")
                || profile
                    .dimensions
                    .get("data")
                    .is_some_and(|value| matches!(value, DimensionValue::Name(name) if name == "grounded"));
            export_summaries.insert(
                name.clone(),
                ExportSemanticSummary {
                    name: name.clone(),
                    kind: export.kind,
                    effect_names,
                    deterministic,
                    replayable,
                    approval_required,
                    grounded_source,
                    grounded_return,
                },
            );
        }
    }

    ModuleSemanticSummary {
        exports: export_summaries,
        agents: agent_summaries,
    }
}

/// A source summarised as a module someone imports, with what it was made
/// from: the source as a checked module, the modules it reached, and the
/// imports that did not load.
struct Summarised {
    summary: ModuleSemanticSummary,
    module: ResolvedModule,
    modules: ModuleResolution,
    load_errors: Vec<ModuleLoadError>,
}

/// The summary of `source`, loaded from `target`, as a module someone
/// imports.
///
/// The modules it imports are loaded first, by [`load_module_graph`] with
/// `admit`, and the source is resolved with the variants of the sum types
/// it imports with `use` from those same loaded modules. It is then
/// checked once, as the checker checks an imported module, to learn what
/// its method calls reach, so the summary follows a method and a call into
/// another module. A type error does not stop the summary (it never did);
/// a lex, parse or resolve error does. An import that did not load is in
/// `load_errors`, and leaves nothing to follow, as the checker's analysis
/// does for a module that did not load: a caller that must not summarise
/// around it (a package's summary) refuses it. `open_source` gives a local
/// file's bytes in place of the disk's (a package's files as published).
fn summarize_root(
    source: &str,
    target: &ImportTarget,
    package_lock: Option<&PackageLockFile>,
    admit: Option<&AdmitImport<'_>>,
    config: Option<&corvid_types::CorvidConfig>,
    open_source: &dyn Fn(&Path) -> Option<Vec<u8>>,
) -> Result<Summarised, String> {
    let tokens = lex(source).map_err(|errors| format!("lex errors: {errors:?}"))?;
    let (file, parse_errors) = parse_file(&tokens);
    if !parse_errors.is_empty() {
        return Err(format!("parse errors: {parse_errors:?}"));
    }
    let (mut modules, load_errors, _) = load_module_graph(&file, target, package_lock, admit, open_source);
    let resolved = if corvid_imports(&file).any(|import| !import.use_items.is_empty()) {
        let variants = imported_variants(&file, &|import| {
            let child = resolve_child_target(target, import, package_lock).ok()?.target.key();
            modules
                .all_modules
                .iter()
                .find(|(path, _)| paths_equivalent(path, &child))
                .map(|(_, module)| module.file.as_ref().clone())
        });
        resolve_with_imported_variants(&file, &variants)
    } else {
        resolve(&file)
    };
    if !resolved.errors.is_empty() {
        return Err(format!("resolve errors: {:?}", resolved.errors));
    }
    record_imported_method_calls(&mut modules, config);
    let checked = if corvid_imports(&file).next().is_some() {
        typecheck_with_config_and_modules(&file, &resolved, config, &modules)
    } else {
        typecheck_with_config(&file, &resolved, config)
    };
    let exports = collect_public_exports(&file, &resolved);
    let module = ResolvedModule {
        source: Arc::new(source.to_string()),
        path: target.key(),
        resolved: Arc::new(resolved),
        file: Arc::new(file),
        exports,
        imports: modules.root_import_map(),
        method_calls: Some(Arc::new(checked.method_calls)),
    };
    let summary = build_semantic_summary(&module, &modules.all_modules, config);
    Ok(Summarised { summary, module, modules, load_errors })
}

fn public_decl<'a>(file: &'a File, name: &str) -> Option<&'a Decl> {
    file.decls.iter().find(|decl| match decl {
        Decl::Type(decl) => decl.name.name == name,
        Decl::Tool(decl) => decl.name.name == name,
        Decl::Prompt(decl) => decl.name.name == name,
        Decl::Agent(decl) => decl.name.name == name,
        _ => false,
    })
}

fn declared_effect_names(decl: &Decl) -> Vec<String> {
    let effects: &[EffectRef] = match decl {
        Decl::Tool(tool) => &tool.effect_row.effects,
        Decl::Prompt(prompt) => &prompt.effect_row.effects,
        Decl::Agent(agent) => &agent.effect_row.effects,
        _ => &[],
    };
    let mut names: Vec<String> = effects
        .iter()
        .map(|effect| effect.name.name.clone())
        .collect();
    if matches!(decl, Decl::Tool(tool) if matches!(tool.effect, Effect::Dangerous)) {
        names.push("dangerous".to_string());
    }
    names
}

fn agent_flags(file: &File, name: &str) -> (bool, bool, bool) {
    let Some(Decl::Agent(agent)) = public_decl(file, name) else {
        return (false, false, false);
    };
    (
        AgentAttribute::is_deterministic(&agent.attributes),
        AgentAttribute::is_replayable(&agent.attributes),
        is_grounded_type(&agent.return_ty),
    )
}

fn is_grounded_type(ty: &TypeRef) -> bool {
    matches!(ty, TypeRef::Generic { name, .. } if name.name == "Grounded")
}

fn requires_approval_trust(value: &DimensionValue) -> bool {
    matches!(value, DimensionValue::Name(name) if name == "human_required" || name == "supervisor_required")
}

fn format_dimension_value(value: &DimensionValue) -> String {
    match value {
        DimensionValue::Bool(value) => value.to_string(),
        DimensionValue::Name(value) => value.clone(),
        DimensionValue::Cost(value) => format!("${value:.4}"),
        DimensionValue::Number(value) => value.to_string(),
        DimensionValue::Streaming { backpressure } => format!("streaming({backpressure:?})"),
        DimensionValue::ConfidenceGated {
            threshold,
            above,
            below,
        } => format!("{}_if_confident({threshold:.3})_else_{}", above, below),
    }
}

fn resolve_child_target(
    parent: &ImportTarget,
    import: &corvid_ast::ImportDecl,
    package_lock: Option<&PackageLockFile>,
) -> Result<ResolvedImportTarget, ModuleLoadError> {
    if let Some(module) = import.module.strip_prefix("std:") {
        return standard_target(parent, import, module);
    }
    let needs_a_file = || ModuleLoadError::ImportNeedsAFile { requested: import.module.clone() };
    match import.source {
        ImportSource::Corvid => match parent {
            ImportTarget::NoFile => Err(needs_a_file()),
            ImportTarget::Standard(_) => standard_target(parent, import, import.module.trim_start_matches("./")),
            ImportTarget::Local(path) => {
                Ok(ResolvedImportTarget {
                    target: ImportTarget::local(resolve_import_path(path, &import.module)),
                    content_hash: import.content_hash.clone(),
                })
            }
            ImportTarget::Remote { url, .. } => {
                let resolved = resolve_remote_url(url, &import.module).map_err(|message| {
                    ModuleLoadError::RemoteFetchError {
                        importing_file: parent.key(),
                        requested: import.module.clone(),
                        url: url.clone(),
                        message,
                    }
                })?;
                Ok(ResolvedImportTarget {
                    target: ImportTarget::remote(resolved),
                    content_hash: import.content_hash.clone(),
                })
            }
        },
        ImportSource::RemoteCorvid => Ok(ResolvedImportTarget {
            target: ImportTarget::remote(import.module.clone()),
            content_hash: import.content_hash.clone(),
        }),
        ImportSource::PackageCorvid => {
            if matches!(parent, ImportTarget::NoFile) {
                return Err(needs_a_file());
            }
            let Some(lockfile) = package_lock else {
                return Err(ModuleLoadError::PackageLockMissing {
                    importing_file: parent.key(),
                    requested: import.module.clone(),
                });
            };
            let Some(entry) = lockfile.lock.find(&import.module) else {
                return Err(ModuleLoadError::PackageNotLocked {
                    importing_file: parent.key(),
                    requested: import.module.clone(),
                    lockfile: Some(lockfile.path.clone()),
                });
            };
            Ok(ResolvedImportTarget {
                target: ImportTarget::remote(entry.url.clone()),
                content_hash: Some(ImportContentHash {
                    algorithm: "sha256".to_string(),
                    hex: entry.sha256.to_ascii_lowercase(),
                    span: import.span,
                }),
            })
        }
        ImportSource::Python => unreachable!("python imports are filtered before module loading"),
        ImportSource::Model => unreachable!("model imports are filtered before module loading"),
    }
}

/// Standard imports resolve against the distribution that compiles the program.
fn standard_target(parent: &ImportTarget, import: &corvid_ast::ImportDecl, module: &str)
    -> Result<ResolvedImportTarget, ModuleLoadError>
{
    let module = module.strip_suffix(".cor").unwrap_or(module);
    let (name, _) = crate::scaffold::BUNDLED_STD.iter()
        .find(|(name, _)| name.strip_suffix(".cor") == Some(module))
        .ok_or_else(|| ModuleLoadError::FileNotFound {
            importing_file: parent.key(),
            requested: import.module.clone(),
            resolved: Path::new("<corvid:std>").join(format!("{module}.cor")),
        })?;
    Ok(ResolvedImportTarget {
        target: ImportTarget::Standard(name),
        content_hash: import.content_hash.clone(),
    })
}

fn load_target_bytes(
    importing_target: &ImportTarget,
    target: &ImportTarget,
    requested_module: &str,
    expected_hash: Option<&ImportContentHash>,
    package_cache: Option<&Path>,
) -> Result<Vec<u8>, ModuleLoadError> {
    match target {
        ImportTarget::Standard(name) => Ok(crate::scaffold::BUNDLED_STD.iter()
            .find(|(file, _)| file == name).expect("validated standard module").1.to_vec()),
        ImportTarget::Local(path) => match std::fs::read(path) {
            Ok(bytes) => Ok(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(ModuleLoadError::FileNotFound {
                    importing_file: importing_target.key(),
                    requested: requested_module.to_string(),
                    resolved: path.clone(),
                })
            }
            Err(e) => Err(ModuleLoadError::ReadError {
                path: path.clone(),
                message: e.to_string(),
            }),
        },
        ImportTarget::Remote { url, .. } => {
            if expected_hash.is_none() {
                return Err(ModuleLoadError::RemoteImportMissingHash {
                    importing_file: importing_target.key(),
                    requested: requested_module.to_string(),
                    url: url.clone(),
                });
            }
            let fetch_error = |message| ModuleLoadError::RemoteFetchError {
                importing_file: importing_target.key(),
                requested: requested_module.to_string(),
                url: url.clone(),
                message,
            };
            if let Some(cache) = package_cache {
                match std::fs::read(cache) {
                    Ok(bytes) => return Ok(bytes), // verified against the lock by dfs_collect
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(fetch_error(format!("cannot read cached artifact: {e}"))),
                }
            }
            // A package in a local registry, and a file it imports from beside
            // itself, which is pinned like any remote module.
            if url.starts_with("file://") {
                let path = Url::parse(url).ok().and_then(|u| u.to_file_path().ok())
                    .ok_or_else(|| fetch_error("invalid file artifact URL".into()))?;
                return std::fs::read(path).map_err(|e| fetch_error(e.to_string()));
            }
            if crate::package_cache::offline() {
                return Err(fetch_error(match package_cache {
                    Some(cache) => format!(
                        "this package file is not in the project's package cache (`{}`), and CORVID_OFFLINE=1 \
                         fetches nothing. Build once without CORVID_OFFLINE, or run `corvid add` for the \
                         package again, to cache it",
                        cache.display()
                    ),
                    None => "artifact unavailable offline (CORVID_OFFLINE=1)".into(),
                }));
            }
            fetch_remote_bytes(url).map_err(fetch_error)
        }
        ImportTarget::NoFile => unreachable!("a source with no file is only ever the root, never an import"),
    }
}

fn fetch_remote_bytes(url: &str) -> Result<Vec<u8>, String> {
    let response = ureq::get(url)
        .call()
        .map_err(|err| err.to_string())?;
    if !(200..=299).contains(&response.status()) {
        return Err(format!("HTTP status {}", response.status()));
    }
    let mut bytes = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(|err| err.to_string())?;
    Ok(bytes)
}

fn resolve_remote_url(base: &str, module: &str) -> Result<String, String> {
    if module.starts_with("https://") || module.starts_with("http://") {
        return Ok(module.to_string());
    }
    let base = Url::parse(base).map_err(|err| err.to_string())?;
    let module = if module.ends_with(".cor") {
        module.to_string()
    } else {
        format!("{module}.cor")
    };
    base.join(&module)
        .map(|url| url.to_string())
        .map_err(|err| err.to_string())
}

/// Recursive DFS that loads the file at `target`, appends any
/// errors to `errors`, and recurses into its own Corvid imports.
/// Three-color cycle detection:
///
/// - `in_progress` carries the DFS stack. A target that's already
///   on it means a cycle.
/// - `loaded` carries fully-processed files. A target there is a
///   repeated visit and is skipped (not a cycle).
fn dfs_collect(
    importing_target: &ImportTarget,
    target: ImportTarget,
    requested_module: &str,
    expected_hash: Option<&ImportContentHash>,
    package_lock: Option<&PackageLockFile>,
    admit: Option<&AdmitImport<'_>>,
    loaded: &mut HashMap<PathBuf, LoadedModule>,
    open_source: &dyn Fn(&Path) -> Option<Vec<u8>>,
    fingerprint: &mut Sha256,
    in_progress: &mut Vec<PathBuf>,
    errors: &mut Vec<ModuleLoadError>,
) {
    // The path as produced by `resolve_import_path` — `parent/module.cor`
    // joined textually, without `..` / `.` resolution. We use this for
    // cycle detection and for the "already loaded" check via
    // `paths_equivalent` (which canonicalizes on demand to handle the
    // non-canonical case).
    let raw_key = target.key();

    // Cycle? The DFS stack contains an earlier occurrence of this
    // path. Emit a cycle error listing the path from the earlier
    // occurrence to here.
    if let Some(idx) = in_progress.iter().position(|p| paths_equivalent(p, &raw_key)) {
        let mut cycle: Vec<PathBuf> = in_progress[idx..].to_vec();
        cycle.push(raw_key);
        errors.push(ModuleLoadError::Cycle { cycle });
        return;
    }

    // Already fully loaded? Not a cycle, just a repeated visit
    // (A imports B and C, both of which import D; D only loads
    // once). Compare via `paths_equivalent` because `loaded`'s keys
    // are canonicalized (see the `canonical` computation below) but
    // `raw_key` here is not.
    if let Some((resolved, module)) = loaded.iter().find(|(p, _)| paths_equivalent(p, &raw_key)) {
        // Refer to the first visit by traversal order, independent of checkout location.
        fingerprint.update(b"ref");
        fingerprint.update((module.ordinal as u64).to_le_bytes());
        if let Some(pin) = expected_hash {
            let actual = corvid_hex::encode(&module.digest);
            if actual != pin.hex {
                errors.push(ModuleLoadError::HashMismatch {
                    importing_file: importing_target.key(),
                    requested: requested_module.to_string(),
                    resolved: resolved.clone(),
                    expected: pin.hex.clone(),
                    actual,
                });
            }
        }
        return;
    }

    // Load and verify the module source. Hash verification runs on
    // the exact bytes before parsing, so a pinned import cannot drift
    // into the compiler under a stale trust boundary.
    // Every file of a locked package (its entry and each file of its own
    // it imports by a pin) is kept in the project's package cache by its
    // digest, so a build with CORVID_OFFLINE=1 needs no registry.
    let cache = package_lock
        .filter(|lock| matches!(&target, ImportTarget::Remote { url, .. } if lock.lock.serves(url)))
        .and_then(|lock| lock.path.parent())
        .zip(expected_hash)
        .map(|(dir, pin)| crate::package_cache::artifact(dir, &pin.hex));
    let buffer = match &target {
        ImportTarget::Local(path) => open_source(path),
        _ => None,
    };
    let bytes = match buffer.map(Ok).unwrap_or_else(|| {
        load_target_bytes(importing_target, &target, requested_module, expected_hash, cache.as_deref())
    }) {
        Ok(bytes) => bytes,
        Err(error) => {
            errors.push(error);
            return;
        }
    };
    // The file successfully loaded — now we can canonicalize the
    // path (`canonicalize_or_input` requires the file to exist for
    // it to actually resolve `..` and `.` segments and symlinks).
    // Storing the canonical form as the `loaded` key is essential
    // for cross-module call dispatch: `typecheck_imported_modules`
    // (corvid-driver/src/pipeline/mod.rs) calls
    // `build_module_resolution` AGAIN with each imported module's
    // path as root, and that nested call canonicalizes its root.
    // The `ImportedCallTarget.module_path` produced by the nested
    // typecheck uses canonical paths; if the outer `all_modules`
    // keys (and therefore `build_imported_def_ids`'s map keys)
    // were non-canonical, the lookup at lowering time would miss
    // and the call would fall back to its original (unmapped)
    // `DefId`, producing `agent <name> is missing from the IR`
    // errors at runtime.
    //
    // This is the bug that was making `rag_qa_bot` fail on Linux
    // CI but pass on Windows — Linux's `canonicalize` aggressively
    // resolves `..` segments while the Windows path comparison
    // happens to match string-equal-with-`..` against the
    // non-canonical key.
    let canonical = canonicalize_or_input(&raw_key);
    let canonical_target = match &target {
        ImportTarget::Local(_) => ImportTarget::local(canonical.clone()),
        _ => target.clone(),
    };

    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    if let Some(expected_hash) = expected_hash {
        let actual = corvid_hex::encode(&digest);
        if actual != expected_hash.hex {
            errors.push(ModuleLoadError::HashMismatch {
                importing_file: importing_target.key(),
                requested: requested_module.to_string(),
                resolved: canonical,
                expected: expected_hash.hex.clone(),
                actual,
            });
            return;
        }
    }
    if let Some(path) = cache.filter(|p| !p.exists()) {
        // A read-only cache can still consume a verified source.
        let _ = crate::package_cache::store(&path, &bytes);
    }
    fingerprint.update(b"source");
    fingerprint.update(digest);
    let source = match String::from_utf8(bytes) {
        Ok(source) => Arc::new(source),
        Err(err) => {
            errors.push(ModuleLoadError::ReadError {
                path: canonical,
                message: format!("imported module is not valid UTF-8: {err}"),
            });
            return;
        }
    };

    // Parse.
    let tokens = match lex(&source) {
        Ok(t) => t,
        Err(e) => {
            errors.push(ModuleLoadError::LexError {
                source: source.clone(),
                path: canonical,
                errors: e,
            });
            return;
        }
    };
    let (file, parse_errors) = parse_file(&tokens);
    if !parse_errors.is_empty() {
        errors.push(ModuleLoadError::ParseErrors {
            source: source.clone(),
            path: canonical.clone(),
            errors: parse_errors,
        });
        // Continue into children anyway — the partial AST may still
        // carry valid imports we want to check for cycles and load.
    }

    // Push, recurse into our own Corvid imports, pop. Children's
    // `resolve_child_target` walks relative to the *canonical*
    // parent path, so children's paths stay consistent with the
    // outer keying.
    in_progress.push(canonical.clone());
    for import in corvid_imports(&file) {
        if admit.is_some_and(|admit| !admit(&canonical_target, import)) {
            continue;
        }
        match resolve_child_target(&canonical_target, import, package_lock) {
            Ok(child) => dfs_collect(
                &canonical_target,
                child.target,
                &import.module,
                child.content_hash.as_ref(),
                package_lock,
                admit,
                loaded,
                open_source,
                fingerprint,
                in_progress,
                errors,
            ),
            Err(error) => errors.push(error),
        }
    }
    in_progress.pop();

    // Mark fully loaded under the canonical key.
    fingerprint.update(b"end");
    let ordinal = loaded.len();
    loaded.insert(canonical, LoadedModule { target: canonical_target, file, source, ordinal, digest });
}

/// One file's Corvid imports resolved against the loaded modules: each
/// `as alias` to its module, each `use` name to its export, and each
/// import by the module it names. The root file's maps and every
/// module's own come from here.
#[allow(clippy::type_complexity)]
fn import_maps(
    importing: &ImportTarget,
    file: &File,
    package_lock: Option<&PackageLockFile>,
    loaded: &HashMap<PathBuf, LoadedModule>,
    all_modules: &HashMap<PathBuf, ResolvedModule>,
) -> (HashMap<String, ResolvedModule>, HashMap<String, ImportedUseTarget>, HashMap<String, ResolvedModule>) {
    let mut modules = HashMap::new();
    let mut imported_uses = HashMap::new();
    let mut root_imports = HashMap::new();
    for import in corvid_imports(file) {
        let loaded_path = resolve_child_target(importing, import, package_lock)
            .ok()
            .map(|resolved| resolved.target.key())
            .and_then(|import_path| {
                loaded
                    .keys()
                    .find(|p| paths_equivalent(p, &import_path))
                    .cloned()
            });
        let Some(loaded_path) = loaded_path else {
            // Loading failed earlier and errors already carry the
            // reason; skip silently here.
            continue;
        };
        let Some(module) = all_modules.get(&loaded_path).cloned() else {
            continue;
        };
        root_imports.insert(import.module.clone(), module.clone());
        if let Some(alias) = import.alias.as_ref() {
            modules.insert(alias.name.clone(), module.clone());
        }
        for item in &import.use_items {
            let lifted = item
                .alias
                .as_ref()
                .map(|alias| alias.name.clone())
                .unwrap_or_else(|| item.name.name.clone());
            if let Some(export) = module.exports.get(&item.name.name) {
                imported_uses.insert(
                    lifted,
                    ImportedUseTarget {
                        module_path: module.path.clone(),
                        export: export.clone(),
                    },
                );
            }
        }
    }

    (modules, imported_uses, root_imports)
}

/// The alias and `use` maps a module keeps of its own imports.
fn module_imports_of(
    aliases: &HashMap<String, ResolvedModule>,
    uses: HashMap<String, ImportedUseTarget>,
) -> ModuleImports {
    ModuleImports {
        aliases: aliases.iter().map(|(alias, module)| (alias.clone(), module.path.clone())).collect(),
        uses,
    }
}

/// Iterator over a file's Corvid imports (skipping Python imports).
pub(crate) fn corvid_imports(file: &File) -> impl Iterator<Item = &corvid_ast::ImportDecl> {
    file.decls.iter().filter_map(|d| match d {
        Decl::Import(i)
            if matches!(
                i.source,
                ImportSource::Corvid | ImportSource::RemoteCorvid | ImportSource::PackageCorvid
            ) =>
        {
            Some(i)
        }
        _ => None,
    })
}

/// `std::fs::canonicalize` fails if the file doesn't exist; we
/// still want a stable, normalised path key so cycle detection
/// works even for not-yet-loaded paths. Canonicalise when we can,
/// fall back to the input path otherwise.
fn canonicalize_or_input(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Compare paths for equivalence. Canonical paths compare byte-
/// identical; non-canonical paths that equal textually compare
/// equal too. Covers the mixed case where one side is canonical
/// (loaded) and the other is not (about-to-load).
fn paths_equivalent(a: &Path, b: &Path) -> bool {
    a == b
        || std::fs::canonicalize(a)
            .ok()
            .zip(std::fs::canonicalize(b).ok())
            .map(|(ca, cb)| ca == cb)
            .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ast::Decl;
    use std::fs;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    /// Write `contents` to `<dir>/<name>.cor`. Returns the written
    /// path.
    fn write_cor(dir: &Path, name: &str, contents: &str) -> PathBuf {
        let path = dir.join(format!("{name}.cor"));
        fs::write(&path, contents).unwrap();
        path
    }

    /// Parse a file from source. Panics on lex/parse error — the
    /// fixtures in these tests are always syntactically valid.
    fn parse_src(src: &str) -> File {
        let tokens = lex(src).expect("lex");
        let (file, errs) = parse_file(&tokens);
        assert!(errs.is_empty(), "parse errs: {errs:?}");
        file
    }

    fn serve_once(path: &'static str, body: impl Into<String>) -> String {
        let body = body.into();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 1024];
            let n = stream.read(&mut request).unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..n]);
            let status = if request.starts_with(&format!("GET {path} ")) {
                "HTTP/1.1 200 OK"
            } else {
                "HTTP/1.1 404 Not Found"
            };
            let body = if status.contains("200") {
                body.as_str()
            } else {
                "not found"
            };
            write!(
                stream,
                "{status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.as_bytes().len(),
                body
            )
            .unwrap();
        });
        format!("http://{addr}{path}")
    }

    #[test]
    fn single_import_populates_module_with_public_exports() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();

        // types.cor: one public type, one private type.
        write_cor(
            root_dir,
            "types",
            "\
public type Receipt:
    ok: Bool

type Internal:
    secret: String
",
        );

        // main.cor: imports types as `t`.
        let main_src = "\
import \"./types\" as t

agent check(r: t.Receipt) -> Bool:
    return true
";
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);

        assert!(errs.is_empty(), "unexpected module-load errors: {errs:?}");
        let module = res.lookup("t").expect("t should be resolved");
        assert!(
            module.exports.contains_key("Receipt"),
            "Receipt should be a public export: {:?}",
            module.exports.keys().collect::<Vec<_>>()
        );
        assert!(
            !module.exports.contains_key("Internal"),
            "Internal is private and must not leak: {:?}",
            module.exports.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn transitive_import_loads_but_does_not_surface_on_root_alias_map() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();

        write_cor(root_dir, "leaf", "public type Leaf:\n    v: Int\n");

        write_cor(
            root_dir,
            "mid",
            "\
import \"./leaf\" as l

public type Mid:
    leaf: l.Leaf
",
        );

        let main_src = "\
import \"./mid\" as m

agent check(m0: m.Mid) -> Bool:
    return true
";
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);

        assert!(errs.is_empty(), "unexpected errs: {errs:?}");
        assert!(res.lookup("m").is_some(), "m should be on the root alias map");
        // Transitively imported `leaf` is loaded (so cycle detection
        // is correct) but does NOT appear under the root's alias
        // namespace. That's the intended semantics.
        assert!(
            res.lookup("l").is_none(),
            "transitive import must not surface on root alias map"
        );
    }

    #[test]
    fn cycle_is_detected_with_path_list() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();

        // a.cor imports b.cor imports a.cor — classic two-step cycle.
        write_cor(
            root_dir,
            "a",
            "\
import \"./b\" as b

public type A:
    v: Int
",
        );
        write_cor(
            root_dir,
            "b",
            "\
import \"./a\" as a

public type B:
    v: Int
",
        );

        let main_src = "\
import \"./a\" as a

agent check(x: a.A) -> Bool:
    return true
";
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (_, errs) = build_module_resolution(&main_file, &main_path);

        let cycle_err = errs
            .iter()
            .find(|e| matches!(e, ModuleLoadError::Cycle { .. }))
            .expect("expected a Cycle error, got: {errs:?}");
        match cycle_err {
            ModuleLoadError::Cycle { cycle } => {
                assert!(
                    cycle.len() >= 2,
                    "cycle should list at least two paths, got: {cycle:?}"
                );
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn missing_file_produces_typed_error() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();

        let main_src = "\
import \"./does_not_exist\" as dne

agent check(x: dne.Thing) -> Bool:
    return true
";
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);

        let found = errs
            .iter()
            .any(|e| matches!(e, ModuleLoadError::FileNotFound { .. }));
        assert!(found, "expected FileNotFound, got: {errs:?}");
        assert!(
            res.lookup("dne").is_none(),
            "unresolved import must not appear in the module map"
        );
    }

    #[test]
    fn import_without_alias_is_dropped_from_modules_map() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();

        write_cor(root_dir, "helpers", "public type H:\n    v: Int\n");

        let main_src = "import \"./helpers\"\n";
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);

        assert!(errs.is_empty(), "unexpected errs: {errs:?}");
        assert!(
            res.modules.is_empty(),
            "imports without alias should be absent from the map"
        );
    }

    #[test]
    fn parse_error_in_imported_file_surfaces_with_path() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();

        // Deliberately broken file (stray `@@` is not valid Corvid).
        let broken_path = root_dir.join("broken.cor");
        fs::write(&broken_path, "@@not valid corvid syntax\n").unwrap();

        let main_src = "import \"./broken\" as b\n";
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (_, errs) = build_module_resolution(&main_file, &main_path);

        let found = errs.iter().any(|e| {
            matches!(
                e,
                ModuleLoadError::ParseErrors { .. } | ModuleLoadError::LexError { .. }
            )
        });
        assert!(
            found,
            "expected ParseErrors/LexError from broken.cor, got: {errs:?}"
        );
    }

    /// Shared imports — two files each importing the same leaf —
    /// should not produce duplicate load errors and should not be
    /// mistaken for a cycle.
    #[test]
    fn diamond_imports_do_not_report_cycle() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();

        write_cor(
            root_dir,
            "leaf",
            "public type Leaf:\n    v: Int\n",
        );
        write_cor(
            root_dir,
            "left",
            "\
import \"./leaf\" as l

public type Left:
    leaf: l.Leaf
",
        );
        write_cor(
            root_dir,
            "right",
            "\
import \"./leaf\" as l

public type Right:
    leaf: l.Leaf
",
        );

        let main_src = "\
import \"./left\" as left
import \"./right\" as right

agent f(x: left.Left, y: right.Right) -> Bool:
    return true
";
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);

        assert!(
            !errs.iter().any(|e| matches!(e, ModuleLoadError::Cycle { .. })),
            "diamond shape must not be reported as a cycle: {errs:?}"
        );
        assert!(res.lookup("left").is_some());
        assert!(res.lookup("right").is_some());
    }

    #[test]
    fn private_declaration_in_imported_file_is_not_exported() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();

        // No `public` marker — file-local only.
        write_cor(
            root_dir,
            "hidden",
            "\
type Internal:
    secret: String

public type Surface:
    ok: Bool
",
        );

        let main_src = "import \"./hidden\" as h\n";
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);
        assert!(errs.is_empty(), "errs: {errs:?}");

        let module = res.lookup("h").unwrap();
        assert!(module.exports.contains_key("Surface"));
        assert!(!module.exports.contains_key("Internal"));
    }

    /// Smoke: empty imports list produces an empty resolution
    /// cleanly and matches the default sentinel.
    #[test]
    fn no_imports_produces_empty_resolution() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();

        let main_src = "agent foo(x: Int) -> Int:\n    return x\n";
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);

        assert!(errs.is_empty());
        assert!(res.modules.is_empty());
    }

    #[test]
    fn python_imports_are_ignored_by_the_loader() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();

        let main_src = "\
import python \"anthropic\" as anthropic effects: network

agent foo(x: Int) -> Int:
    return x
";
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);
        assert!(errs.is_empty(), "python imports should not error: {errs:?}");
        assert!(res.modules.is_empty(), "only Corvid imports show up");

        // Sanity: the parser really did produce a Python import.
        let imports: Vec<_> = main_file
            .decls
            .iter()
            .filter_map(|d| match d {
                Decl::Import(i) => Some(i),
                _ => None,
            })
            .collect();
        assert_eq!(imports.len(), 1);
    }

    #[test]
    fn hash_pinned_import_loads_when_digest_matches() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();
        let module_src = "public type Policy:\n    ok: Bool\n";
        write_cor(root_dir, "policy", module_src);
        let digest = crate::import_integrity::sha256_hex(module_src.as_bytes());
        let main_src = format!(
            "\
import \"./policy\" hash:sha256:{digest} as p

agent check(x: p.Policy) -> Bool:
    return true
"
        );
        let main_path = write_cor(root_dir, "main", &main_src);
        let main_file = parse_src(&main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);

        assert!(errs.is_empty(), "unexpected errs: {errs:?}");
        assert!(res.lookup("p").is_some());
    }

    #[test]
    fn hash_pinned_import_fails_closed_when_digest_mismatches() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();
        write_cor(root_dir, "policy", "public type Policy:\n    ok: Bool\n");
        let wrong = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let main_src = format!(
            "\
import \"./policy\" hash:sha256:{wrong} as p

agent check() -> Bool:
    return true
"
        );
        let main_path = write_cor(root_dir, "main", &main_src);
        let main_file = parse_src(&main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);

        assert!(
            errs.iter()
                .any(|err| matches!(err, ModuleLoadError::HashMismatch { .. })),
            "expected HashMismatch, got {errs:?}"
        );
        assert!(
            res.lookup("p").is_none(),
            "mismatched module must not enter alias map"
        );
    }

    #[test]
    fn remote_hash_pinned_import_loads_when_digest_matches() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();
        let module_src = "public type RemotePolicy:\n    ok: Bool\n";
        let digest = crate::import_integrity::sha256_hex(module_src.as_bytes());
        let url = serve_once("/policy.cor", module_src);
        let main_src = format!(
            "\
import \"{url}\" hash:sha256:{digest} as p

agent check(x: p.RemotePolicy) -> Bool:
    return true
"
        );
        let main_path = write_cor(root_dir, "main", &main_src);
        let main_file = parse_src(&main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);

        assert!(errs.is_empty(), "unexpected errs: {errs:?}");
        assert!(res.lookup("p").is_some());
    }

    #[test]
    fn remote_hash_pinned_import_fails_closed_when_digest_mismatches() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();
        let url = serve_once("/policy.cor", "public type RemotePolicy:\n    ok: Bool\n");
        let wrong = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let main_src = format!(
            "\
import \"{url}\" hash:sha256:{wrong} as p

agent check() -> Bool:
    return true
"
        );
        let main_path = write_cor(root_dir, "main", &main_src);
        let main_file = parse_src(&main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);

        assert!(
            errs.iter()
                .any(|err| matches!(err, ModuleLoadError::HashMismatch { .. })),
            "expected HashMismatch, got {errs:?}"
        );
        assert!(res.lookup("p").is_none());
    }

    #[test]
    fn package_import_resolves_through_lockfile_and_hash_verifies() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();
        let package_src = "\
public type SafetyReceipt:
    id: String
";
        let digest = sha256_hex(package_src.as_bytes());
        let url = serve_once("/safety-baseline-v2.3.cor", package_src);
        fs::write(
            root_dir.join("Corvid.lock"),
            format!(
                "\
[[package]]
uri = \"corvid://@anthropic/safety-baseline/v2.3\"
url = \"{url}\"
sha256 = \"{digest}\"
registry = \"https://packages.example.test/index.toml\"
signature = \"unsigned:test-fixture\"
"
            ),
        )
        .unwrap();
        let main_src = "\
import \"corvid://@anthropic/safety-baseline/v2.3\" as safety

agent check(r: safety.SafetyReceipt) -> String:
    return r.id
";
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (res, errs) = build_module_resolution(&main_file, &main_path);

        assert!(errs.is_empty(), "unexpected package-load errors: {errs:?}");
        let module = res.lookup("safety").expect("package alias");
        assert!(module.exports.contains_key("SafetyReceipt"));
    }

    #[test]
    fn package_import_without_lockfile_fails_closed() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();
        let main_src = r#"import "corvid://@anthropic/safety-baseline/v2.3" as safety"#;
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (_res, errs) = build_module_resolution(&main_file, &main_path);

        assert!(errs.iter().any(|err| matches!(
            err,
            ModuleLoadError::PackageLockMissing { requested, .. }
                if requested == "corvid://@anthropic/safety-baseline/v2.3"
        )));
    }

    #[test]
    fn package_import_lock_hash_mismatch_fails_closed() {
        let tmp = tempfile::tempdir().unwrap();
        let root_dir = tmp.path();
        let package_src = "public type SafetyReceipt:\n    id: String\n";
        let url = serve_once("/safety-baseline-v2.3.cor", package_src);
        fs::write(
            root_dir.join("Corvid.lock"),
            format!(
                "\
[[package]]
uri = \"corvid://@anthropic/safety-baseline/v2.3\"
url = \"{url}\"
sha256 = \"0000000000000000000000000000000000000000000000000000000000000000\"
"
            ),
        )
        .unwrap();
        let main_src = r#"import "corvid://@anthropic/safety-baseline/v2.3" as safety"#;
        let main_path = write_cor(root_dir, "main", main_src);
        let main_file = parse_src(main_src);

        let (_res, errs) = build_module_resolution(&main_file, &main_path);

        assert!(errs.iter().any(|err| matches!(
            err,
            ModuleLoadError::HashMismatch { requested, .. }
                if requested == "corvid://@anthropic/safety-baseline/v2.3"
        )));
    }
}
