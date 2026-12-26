//! Cross-file module resolution for Corvid `.cor` imports.
//!
//! When a source file contains `import "./path" as alias`, downstream
//! passes need to be able to look up `alias.Name` in the imported
//! file's exported symbol table. This module defines the shared
//! structures that carry that information across the resolver + type
//! checker boundary.
//!
//! The loader itself — which file-system walking + parsing happens
//! when — lives outside this crate so that `corvid-resolve` does not
//! depend on `corvid-syntax`. The driver populates the structures
//! here; the checker consumes them.
//!
//! The design deliberately separates three passes:
//!
//! 1. **Collect** — BFS from the root file, gather every reachable
//!    import path. Cycle detection runs here.
//! 2. **Resolve** — for each collected file, call `resolve(&file)`
//!    to produce a `Resolved`. This is the existing per-file pass,
//!    unchanged.
//! 3. **Package** — build a [`ModuleResolution`] by pairing each
//!    alias in the root's imports with its resolved module +
//!    public-export table.
//!
//! The checker receives the root file's `Resolved` plus the
//! `ModuleResolution`. When it encounters `TypeRef::Qualified`, it
//! looks up the alias → module → export. Visibility is enforced at
//! export-collection time: private declarations simply don't appear
//! in [`ResolvedModule::exports`].

use corvid_ast::{DimensionValue, File, Field, Visibility};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::scope::{DeclKind, DefId};
use crate::Resolved;

/// A single exported top-level declaration of a module. Only
/// `Visibility::Public` (or `Visibility::PublicPackage`) decls ever
/// make it into a module's `exports` map — the private-by-default
/// rule from `lang-pub-toplevel` is enforced here, so consumers
/// can't accidentally use a file-local declaration across the
/// import boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclExport {
    pub def_id: DefId,
    pub kind: DeclKind,
    /// Name as declared; duplicated from the symbol table entry
    /// so consumers don't need to chase the def_id for trivial
    /// error messages.
    pub name: String,
    /// Struct fields for exported `type` declarations. Non-type
    /// exports leave this empty. Carrying the surface `TypeRef`s is
    /// intentional: the consumer resolves field types in the imported
    /// module's own symbol context, preserving the file boundary.
    pub type_fields: Option<Vec<Field>>,
}

/// A module referenced from the root file's `import` statements.
/// Carries a resolved view of the imported file + the set of its
/// public symbols, keyed by name for O(1) qualified-name lookup.
#[derive(Debug, Clone)]
pub struct ResolvedModule {
    /// Source snapshot whose byte offsets are used in this module.
    pub source: Arc<String>,
    /// Canonical path of the imported file on disk.
    pub path: PathBuf,
    /// Resolver output for the imported file. Held behind `Arc` so
    /// the same module can be shared if multiple files in the
    /// project import it.
    pub resolved: Arc<Resolved>,
    /// Parsed AST for the imported file. The type checker needs this
    /// to inspect struct fields by imported `DefId` without
    /// re-registering them as synthetic local declarations.
    pub file: Arc<File>,
    /// Public top-level declarations, indexed by name. Private
    /// declarations are deliberately absent — the visibility check
    /// is enforced at insertion time, not at lookup time, so we
    /// cannot accidentally leak a private binding by forgetting to
    /// check visibility on the consumer side.
    pub exports: HashMap<String, DeclExport>,
    /// This module's own Corvid imports, so a call it makes into another
    /// module can be followed (the cost analysis behind `@budget` follows
    /// it). Built by the function that builds the root file's maps.
    pub imports: ModuleImports,
    /// The declared method each `value.name(...)` call in this module
    /// reaches, keyed by where `name` is written: the module's own type
    /// check's answer (`Checked::method_calls`), so the effect, cost and
    /// approval analyses follow a method called inside the module as they
    /// follow one in the root file. `None` until the module is checked;
    /// the checker checks each module still `None` before it follows a
    /// call into it, so an analysis never walks past a method.
    pub method_calls: Option<Arc<HashMap<corvid_ast::Span, DefId>>>,
}

/// One file's Corvid imports: each `import ... as alias` to the module's
/// path, and each name a `use` lifts to its export.
#[derive(Debug, Clone, Default)]
pub struct ModuleImports {
    pub aliases: HashMap<String, PathBuf>,
    pub uses: HashMap<String, ImportedUseTarget>,
}

/// Public semantic contract for one imported module. The summary is
/// intentionally export-keyed and serializable so CLI/reporting tools
/// and the package registry can show the same facts the checker uses for
/// import requirements. The driver builds it after the module is checked,
/// from the checker's own analysis of what each agent reaches (through
/// methods and further imports), never at load time.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModuleSemanticSummary {
    pub exports: BTreeMap<String, ExportSemanticSummary>,
    pub agents: BTreeMap<String, AgentSemanticSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportSemanticSummary {
    pub name: String,
    pub kind: DeclKind,
    pub effect_names: Vec<String>,
    pub deterministic: bool,
    pub replayable: bool,
    pub approval_required: bool,
    pub grounded_source: bool,
    pub grounded_return: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentSemanticSummary {
    pub name: String,
    pub deterministic: bool,
    pub replayable: bool,
    pub composed_dimensions: BTreeMap<String, DimensionValue>,
    pub violations: Vec<String>,
    pub cost: Option<DimensionValue>,
    pub approval_required: bool,
    pub grounded_return: bool,
}

/// A public declaration lifted into the importing file's unqualified
/// namespace by `import "./path" use Name, Other as Alias`.
#[derive(Debug, Clone)]
pub struct ImportedUseTarget {
    pub module_path: PathBuf,
    pub export: DeclExport,
}

/// The module graph for a single root compilation. Maps each
/// `import ... as alias` in the root file to its `ResolvedModule`.
/// Aliases are unique within a file (enforced by the resolver's
/// duplicate-decl check), so the `HashMap` is safe to key on
/// alias name.
///
/// When the root file has no Corvid imports, `modules` is empty
/// and the checker proceeds with single-file semantics unchanged.
#[derive(Debug, Clone, Default)]
pub struct ModuleResolution {
    pub modules: HashMap<String, ResolvedModule>,
    pub imported_uses: HashMap<String, ImportedUseTarget>,
    pub root_imports: HashMap<String, ResolvedModule>,
    /// Every loaded module keyed by canonical-ish path, including
    /// transitive imports. The root alias map above controls what
    /// names the root file may use; this path map lets the checker
    /// resolve field types inside an imported module's own context.
    pub all_modules: HashMap<PathBuf, ResolvedModule>,
}

impl ModuleResolution {
    pub fn empty() -> Self {
        Self::default()
    }

    /// The root file's imports in the shape every module's are kept in.
    pub fn root_import_map(&self) -> ModuleImports {
        ModuleImports {
            aliases: self.modules.iter().map(|(alias, module)| (alias.clone(), module.path.clone())).collect(),
            uses: self.imported_uses.clone(),
        }
    }

    pub fn lookup(&self, alias: &str) -> Option<&ResolvedModule> {
        self.modules.get(alias)
    }

    pub fn lookup_by_path(&self, path: &Path) -> Option<&ResolvedModule> {
        self.all_modules.get(path).or_else(|| {
            self.all_modules
                .iter()
                .find_map(|(p, module)| if p == path { Some(module) } else { None })
        })
    }

    pub fn lookup_member(&self, alias: &str, name: &str) -> ModuleLookup<'_> {
        match self.modules.get(alias) {
            None => ModuleLookup::UnknownAlias,
            Some(module) => match module.exports.get(name) {
                Some(export) => ModuleLookup::Found { module, export },
                None => {
                    // The member didn't resolve as a public export.
                    // Distinguish "exists but private" (the file
                    // declared it without `pub`) from "doesn't exist
                    // at all" for a better error message.
                    let is_private = module
                        .resolved
                        .symbols
                        .lookup_def(name)
                        .is_some();
                    if is_private {
                        ModuleLookup::Private
                    } else {
                        ModuleLookup::UnknownMember
                    }
                }
            },
        }
    }

    pub fn lookup_imported_use(&self, name: &str) -> Option<&ImportedUseTarget> {
        self.imported_uses.get(name)
    }

    pub fn lookup_root_import(&self, module: &str) -> Option<&ResolvedModule> {
        self.root_imports.get(module)
    }

    /// Every loaded module's path, each after the modules it imports, so
    /// checking them in this order checks a module's imports before it.
    /// Ties are broken by path, so the order is the same on every run. A
    /// cycle (already an error) is broken where the walk meets it.
    pub fn modules_in_import_order(&self) -> Vec<PathBuf> {
        fn visit(
            path: &Path,
            all: &HashMap<PathBuf, ResolvedModule>,
            seen: &mut std::collections::HashSet<PathBuf>,
            order: &mut Vec<PathBuf>,
        ) {
            let Some(module) = all.get(path) else { return };
            if !seen.insert(path.to_path_buf()) {
                return;
            }
            let mut imported: Vec<&PathBuf> = module
                .imports
                .aliases
                .values()
                .chain(module.imports.uses.values().map(|used| &used.module_path))
                .collect();
            imported.sort();
            imported.dedup();
            for child in imported {
                visit(child, all, seen, order);
            }
            order.push(path.to_path_buf());
        }
        let mut paths: Vec<&PathBuf> = self.all_modules.keys().collect();
        paths.sort();
        let mut seen = std::collections::HashSet::new();
        let mut order = Vec::new();
        for path in paths {
            visit(path, &self.all_modules, &mut seen, &mut order);
        }
        order
    }

    /// Record what the method calls of each module in `tables`, by path,
    /// reach, in every map of this resolution that holds the module. A
    /// module not in `tables` is left as it was.
    pub fn record_method_calls(&mut self, tables: &HashMap<PathBuf, Arc<HashMap<corvid_ast::Span, DefId>>>) {
        let maps = self
            .all_modules
            .values_mut()
            .chain(self.modules.values_mut())
            .chain(self.root_imports.values_mut());
        for module in maps {
            if let Some(calls) = tables.get(&module.path) {
                module.method_calls = Some(calls.clone());
            }
        }
    }

    /// The resolution the module at `path` is checked with, built from
    /// the modules already loaded here: its own aliases and `use` names,
    /// and every loaded module. Its `root_imports` holds the modules it
    /// names, keyed by path, since the text of its imports is not kept
    /// (the checker reads only that map's modules). A module whose method
    /// calls are not recorded yet is given none, so checking this one
    /// never starts checking those again.
    pub fn for_module(&self, path: &Path) -> Option<ModuleResolution> {
        let module = self.all_modules.get(path)?;
        let mut all_modules = self.all_modules.clone();
        for other in all_modules.values_mut() {
            other.method_calls.get_or_insert_with(Default::default);
        }
        let modules: HashMap<String, ResolvedModule> = module
            .imports
            .aliases
            .iter()
            .filter_map(|(alias, path)| Some((alias.clone(), all_modules.get(path)?.clone())))
            .collect();
        let root_imports = module
            .imports
            .aliases
            .values()
            .chain(module.imports.uses.values().map(|used| &used.module_path))
            .filter_map(|path| Some((path.display().to_string(), all_modules.get(path)?.clone())))
            .collect();
        Some(ModuleResolution { modules, imported_uses: module.imports.uses.clone(), root_imports, all_modules })
    }
}

/// The three outcomes of `alias.Name` lookup. Each maps naturally
/// to a typed error message the checker can surface.
#[derive(Debug)]
pub enum ModuleLookup<'a> {
    Found {
        module: &'a ResolvedModule,
        export: &'a DeclExport,
    },
    /// The alias itself didn't refer to a known import.
    UnknownAlias,
    /// The imported file has a declaration named `name`, but it's
    /// private (no `public` / `public(package)` modifier). The
    /// visibility check is the whole point of `lang-pub-toplevel`.
    Private,
    /// The imported file has no top-level declaration called `name`,
    /// publicly or privately.
    UnknownMember,
}

/// Collect the public-export map for an already-resolved file.
/// Called by the driver's module-loading pass once each module is
/// fully resolved. Skips any declaration whose `Visibility` is
/// `Private`, so the resulting map only contains names that are
/// legitimately importable.
pub fn collect_public_exports(file: &File, resolved: &Resolved) -> HashMap<String, DeclExport> {
    let mut out = HashMap::new();
    for decl in &file.decls {
        let (name, visibility, kind, type_fields) = match decl {
            corvid_ast::Decl::Type(t) => (
                t.name.name.as_str(),
                t.visibility,
                DeclKind::Type,
                Some(t.fields.clone()),
            ),
            corvid_ast::Decl::Store(s) => (
                s.name.name.as_str(),
                s.visibility,
                DeclKind::Store,
                Some(s.fields.clone()),
            ),
            corvid_ast::Decl::Tool(t) => (t.name.name.as_str(), t.visibility, DeclKind::Tool, None),
            corvid_ast::Decl::Prompt(p) => {
                (p.name.name.as_str(), p.visibility, DeclKind::Prompt, None)
            }
            corvid_ast::Decl::Agent(a) => {
                (a.name.name.as_str(), a.visibility, DeclKind::Agent, None)
            }
            // Slice 45r: `public fn` exports like an agent.
            corvid_ast::Decl::Fn(f) => (f.name.name.as_str(), f.visibility, DeclKind::Fn, None),
            // Slice 45o: effects and models are exportable.
            corvid_ast::Decl::Effect(e) => {
                (e.name.name.as_str(), e.visibility, DeclKind::Effect, None)
            }
            corvid_ast::Decl::Model(m) => {
                (m.name.name.as_str(), m.visibility, DeclKind::Model, None)
            }
            // B09 P11: a database other modules put their tables in.
            corvid_ast::Decl::Database(d) => {
                (d.name.name.as_str(), d.visibility, DeclKind::Database, None)
            }
            // Imports, evals, extends don't carry module-level
            // visibility. `extend` methods do, but those ride on the
            // underlying type's visibility and aren't top-level
            // exports themselves (audited in slice 45o — the method
            // path already flows through the type's export).
            _ => continue,
        };
        if matches!(visibility, Visibility::Private) {
            continue;
        }
        if let Some(def_id) = resolved.symbols.lookup_def(name) {
            out.insert(
                name.to_string(),
                DeclExport {
                    def_id,
                    kind,
                    name: name.to_string(),
                    type_fields,
                },
            );
        }
    }
    out
}

/// Canonicalize an import path relative to the importing file.
/// `./foo` becomes `<dir>/foo.cor`; `../bar/baz` becomes the
/// corresponding absolute path. The `.cor` extension is implicit
/// in the Corvid import syntax, so this helper adds it when the
/// user wrote a bare name.
pub fn resolve_import_path(importing_file: &Path, module: &str) -> PathBuf {
    // A component's public signature may refer to its own import of std:ui.
    // Use the bundled module identity when resolving that transitive type.
    if matches!(module, "std:ui" | "std:ui.cor") {
        return Path::new("<corvid:std>").join("ui.cor");
    }
    let mut candidate = beside(importing_file, module);
    if candidate.extension().is_none() {
        candidate.set_extension("cor");
    }
    candidate
}

/// The file an `import python "./..."` names: found from the folder of the
/// importing file, as [`resolve_import_path`] finds a Corvid one. `.py` may
/// be left out. `None` for an installed module, which has no path.
pub fn resolve_python_import_path(importing_file: &Path, module: &str) -> Option<PathBuf> {
    if !(module.starts_with("./") || module.starts_with("../")) {
        return None;
    }
    let candidate = beside(importing_file, module);
    if candidate.extension().is_some_and(|extension| extension == "py") {
        return Some(candidate);
    }
    let mut name = candidate.into_os_string();
    name.push(".py");
    Some(PathBuf::from(name))
}

fn beside(importing_file: &Path, module: &str) -> PathBuf {
    importing_file.parent().unwrap_or(Path::new("")).join(module)
}

/// Stable synthetic key for remote Corvid modules. Remote modules do not
/// live on the local filesystem, but downstream passes already use
/// `PathBuf` as the module identity key. Hex-encoding the URL bytes keeps
/// exact URLs collision-free without adding hashing dependencies here.
pub fn remote_import_path(url: &str) -> PathBuf {
    PathBuf::from(format!("<remote:{}>", corvid_hex::encode(url.as_bytes())))
}

/// The URL a [`remote_import_path`] key stands for, or `None` for any
/// other path. A remote module checked on its own resolves its imports
/// against this URL, as the loader did when it fetched it.
pub fn remote_import_url(path: &Path) -> Option<String> {
    let hex = path.to_str()?.strip_prefix("<remote:")?.strip_suffix('>')?;
    String::from_utf8(corvid_hex::decode(hex).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_import_path_appends_cor_extension() {
        let base = Path::new("/proj/src/main.cor");
        let resolved = resolve_import_path(base, "./default_policy");
        assert_eq!(resolved, PathBuf::from("/proj/src/./default_policy.cor"));
    }

    #[test]
    fn resolve_import_path_preserves_explicit_extension() {
        let base = Path::new("/proj/src/main.cor");
        let resolved = resolve_import_path(base, "./types.cor");
        assert_eq!(resolved, PathBuf::from("/proj/src/./types.cor"));
    }

    #[test]
    fn resolve_import_path_supports_parent_dir() {
        let base = Path::new("/proj/src/policies/team.cor");
        let resolved = resolve_import_path(base, "../shared/types");
        assert_eq!(
            resolved,
            PathBuf::from("/proj/src/policies/../shared/types.cor")
        );
    }

    #[test]
    fn a_python_import_is_a_file_only_when_it_is_written_as_a_path() {
        let base = Path::new("/proj/src/main.cor");
        let file = |module| resolve_python_import_path(base, module);
        assert_eq!(file("numpy"), None);
        assert_eq!(file("sklearn.metrics"), None);
        assert_eq!(file("./crunch"), Some(PathBuf::from("/proj/src/./crunch.py")));
        assert_eq!(file("./crunch.py"), Some(PathBuf::from("/proj/src/./crunch.py")));
        assert_eq!(file("./crunch.v2"), Some(PathBuf::from("/proj/src/./crunch.v2.py")));
        assert_eq!(file("../python/crunch"), Some(PathBuf::from("/proj/src/../python/crunch.py")));
    }

    #[test]
    fn remote_import_path_is_stable_and_url_specific() {
        let first = remote_import_path("https://example.com/policy.cor");
        let second = remote_import_path("https://example.com/policy.cor");
        let other = remote_import_path("https://example.com/other.cor");
        assert_eq!(first, second);
        assert_ne!(first, other);
    }

    #[test]
    fn a_remote_import_key_gives_back_its_url() {
        let url = "https://example.com/pkg/helpers.cor";
        assert_eq!(remote_import_url(&remote_import_path(url)).as_deref(), Some(url));
        assert_eq!(remote_import_url(Path::new("/proj/src/main.cor")), None);
    }

    #[test]
    fn empty_module_resolution_is_useful_sentinel() {
        let r = ModuleResolution::empty();
        assert!(r.modules.is_empty());
        assert!(matches!(r.lookup_member("p", "Foo"), ModuleLookup::UnknownAlias));
    }
}
