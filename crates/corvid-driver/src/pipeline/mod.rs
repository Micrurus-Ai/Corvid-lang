//! Frontend pipeline entry points and the cross-cutting helpers
//! that walk the module-import graph during typecheck and adapt
//! `ModuleLoadError` into per-import diagnostics.
//!
//! Each public entry lives in its own sibling module — currently
//! just [`compile`] (Python source emit). The IR and ABI variants
//! still live in `lib.rs` and migrate here in follow-up commits.
//!
//! The shared `DriverTypecheck*` types and `typecheck_driver_file`
//! / `lower_driver_file` helpers stay here because every pipeline
//! variant needs them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use corvid_ast::{Decl, File, ImportSource, Span};
use corvid_resolve::{ModuleResolution, Resolved};
use corvid_types::{
    typecheck_with_config, typecheck_with_config_and_modules, typecheck_with_models, Checked, CorvidConfig, ModelTable,
};

use corvid_ir::{lower, lower_with_modules, IrFile};

use crate::diagnostic::Diagnostic;
use crate::modules::{resolve_module_graph, ModuleLoadError};

mod abi;
mod contract_types;
mod compile;
mod ir;
mod local_prompts;
mod model_imports;

pub use abi::{compile_to_abi_with_config, compile_to_application_contract_with_config};
pub(crate) use abi::compile_to_application_contract_with_sources;
pub use compile::{
    analyze_with_config_at_path, analyze_with_open_sources, compile, compile_with_config,
    CompileResult,
};
pub use ir::{
    compile_program_at_path, compile_to_ir, compile_to_ir_with_config,
    compile_to_ir_with_config_at_path, CompiledProgram,
};

pub(crate) struct DriverTypecheck {
    pub(crate) checked: Checked,
    pub(crate) modules: Option<ModuleResolution>,
    schema_imports: HashMap<PathBuf, contract_types::Imports>,
    import_fingerprint: Option<[u8; 32]>,
    pub(crate) module_checked: HashMap<PathBuf, Checked>,
    /// The model files the program imports, opened (B51).
    pub(crate) models: ModelTable,
}

pub(crate) struct DriverTypecheckOutcome {
    pub result: DriverTypecheck,
    pub diagnostics: Vec<Diagnostic>,
}

pub(crate) fn typecheck_driver_file(
    file: &File,
    resolved: &Resolved,
    source_path: &Path,
    config: Option<&CorvidConfig>,
) -> DriverTypecheckOutcome {
    typecheck_with_sources(file, resolved, source_path, config, &|_| None)
}

pub(crate) fn typecheck_with_sources(
    file: &File,
    resolved: &Resolved,
    source_path: &Path,
    config: Option<&CorvidConfig>,
    open_source: &dyn Fn(&Path) -> Option<Vec<u8>>,
) -> DriverTypecheckOutcome {
    let (models, mut model_diagnostics) = if model_imports::has_model_imports(file) {
        model_imports::load_model_imports(file, source_path, config)
    } else {
        (ModelTable::default(), Vec::new())
    };
    // A `corvid.toml` that cannot be read is an error, never a project
    // with no settings.
    if config.is_none() {
        if let Some((path, message)) = crate::config_loader::unreadable_config_for(source_path) {
            model_diagnostics.push(Diagnostic::from(corvid_types::TypeError::new(
                corvid_types::TypeErrorKind::ConfigUnreadable { path: path.display().to_string(), message },
                Span::new(0, 0),
            )));
        }
    }
    if has_corvid_imports(file) {
        let (modules, load_errors, digest) = resolve_module_graph(file, source_path, open_source);
        let mut diagnostics = model_diagnostics;
        diagnostics.extend(load_errors.into_iter().flat_map(module_load_error_diagnostics));
        let checked = typecheck_with_models(file, resolved, config, Some(&modules), &models);
        let (module_checked, schema_imports, module_diagnostics) =
            typecheck_imported_modules(&modules, config, open_source);
        diagnostics.extend(module_diagnostics);
        DriverTypecheckOutcome {
            result: DriverTypecheck {
                checked,
                modules: Some(modules),
                import_fingerprint: Some(digest),
                module_checked,
                schema_imports,
                models,
            },
            diagnostics,
        }
    } else {
        DriverTypecheckOutcome {
            result: DriverTypecheck {
                checked: typecheck_with_models(file, resolved, config, None, &models),
                modules: None,
                schema_imports: HashMap::new(),
                import_fingerprint: None,
                module_checked: HashMap::new(),
                models,
            },
            diagnostics: model_diagnostics,
        }
    }
}

pub(crate) fn lower_driver_file(
    file: &File,
    resolved: &Resolved,
    typechecked: &DriverTypecheck,
) -> Result<IrFile, Vec<Diagnostic>> {
    let mut ir = match &typechecked.modules {
        Some(modules) => lower_with_modules(
            file,
            resolved,
            &typechecked.checked,
            modules,
            &typechecked.module_checked,
        ),
        None => lower(file, resolved, &typechecked.checked),
    };
    ir.import_fingerprint = typechecked.import_fingerprint;
    // Each model import carries the file the driver opened (B51), so the
    // run uses the same model or tokenizer the program was checked against.
    for import in &mut ir.imports {
        if let (corvid_ir::IrImportSource::Model, Some(alias)) = (&import.source, &import.alias) {
            import.model = typechecked.models.get(alias).cloned();
        }
    }
    let diagnostics = local_prompts::local_prompt_diagnostics(&ir, &typechecked.checked.local_prompts, &typechecked.models);
    if diagnostics.is_empty() {
        Ok(ir)
    } else {
        Err(diagnostics)
    }
}

fn typecheck_imported_modules(
    modules: &ModuleResolution,
    config: Option<&CorvidConfig>,
    open_source: &dyn Fn(&Path) -> Option<Vec<u8>>,
) -> (HashMap<PathBuf, Checked>, HashMap<PathBuf, contract_types::Imports>, Vec<Diagnostic>) {
    let mut schema_imports = HashMap::new();
    let mut checked_by_path = HashMap::new();
    let mut diagnostics = Vec::new();
    let mut loaded = modules.all_modules.values().collect::<Vec<_>>();
    loaded.sort_by(|a, b| a.path.cmp(&b.path));

    for module in loaded {
        diagnostics.extend(module.resolved.errors.iter().cloned().map(|err| Diagnostic {
            origin: Some((module.path.clone(), module.source.clone())),
            ..Diagnostic::from(err)
        }));
        // Narrowed by refusing: a model imported by an imported module is
        // not opened yet, so its calls could not be typed; it is refused
        // by name rather than checked as unknown.
        for decl in &module.file.decls {
            if let Decl::Import(import) = decl {
                if import.source == ImportSource::Model {
                    diagnostics.push(Diagnostic {
                        origin: Some((module.path.clone(), module.source.clone())),
                        span: import.span,
                        message: format!(
                            "the model `{}` is imported by an imported module; for now a model is imported by the program's own file",
                            import.module
                        ),
                        hint: Some("import the model in the file you check or run, and pass it what the module needs".to_string()),
                        code: "E0339",
                    });
                }
            }
        }
        let (module_resolution, load_errors, _) =
            resolve_module_graph(&module.file, &module.path, open_source);
        diagnostics.extend(
            load_errors
                .into_iter()
                .flat_map(module_load_error_diagnostics),
        );
        let checked = if has_corvid_imports(&module.file) {
            schema_imports.insert(module.path.clone(), contract_types::Imports::from(&module_resolution));
            typecheck_with_config_and_modules(
                &module.file,
                &module.resolved,
                config,
                &module_resolution,
            )
        } else {
            typecheck_with_config(&module.file, &module.resolved, config)
        };
        diagnostics.extend(checked.errors.iter().cloned().map(|err| {
            let mut diagnostic = Diagnostic::from(err);
            diagnostic.origin = Some((module.path.clone(), module.source.clone()));
            diagnostic
        }));
        checked_by_path.insert(module.path.clone(), checked);
    }

    (checked_by_path, schema_imports, diagnostics)
}

fn has_corvid_imports(file: &File) -> bool {
    file.decls.iter().any(|decl| {
        matches!(
            decl,
            Decl::Import(import)
                if matches!(
                    import.source,
                    ImportSource::Corvid | ImportSource::RemoteCorvid | ImportSource::PackageCorvid
                )
        )
    })
}

fn module_load_error_diagnostics(error: ModuleLoadError) -> Vec<Diagnostic> {
    let top = Span::new(0, 0);
    match error {
        ModuleLoadError::FileNotFound {
            importing_file,
            requested,
            resolved,
        } => vec![Diagnostic {
            origin: None,
            span: top,
            message: format!(
                "import `{requested}` from `{}` could not be found at `{}`",
                importing_file.display(),
                resolved.display()
            ),
            hint: Some("check the import path relative to the importing `.cor` file".into()),
            code: "E0330",
        }],
        ModuleLoadError::ReadError { path, message } => vec![Diagnostic {
            origin: None,
            span: top,
            message: format!("failed to read imported module `{}`: {message}", path.display()),
            hint: None,
            code: "E0331",
        }],
        ModuleLoadError::LexError { path, source, errors } => errors
            .into_iter()
            .map(|err| Diagnostic {
                origin: Some((path.clone(), source.clone())),
                ..Diagnostic::from(err)
            })
            .collect(),
        ModuleLoadError::ParseErrors { path, source, errors } => errors
            .into_iter()
            .map(|err| Diagnostic {
                origin: Some((path.clone(), source.clone())),
                ..Diagnostic::from(err)
            })
            .collect(),
        ModuleLoadError::HashMismatch {
            importing_file,
            requested,
            resolved,
            expected,
            actual,
        } => vec![Diagnostic {
            origin: None,
            span: top,
            message: format!(
                "import `{requested}` from `{}` failed content-hash verification at `{}`",
                importing_file.display(),
                resolved.display()
            ),
            hint: Some(format!(
                "expected sha256:{expected}, actual sha256:{actual}; review the imported source before updating the pin"
            )),
            code: "E0332",
        }],
        ModuleLoadError::RemoteImportMissingHash {
            importing_file,
            requested,
            url,
        } => vec![Diagnostic {
            origin: None,
            span: top,
            message: format!(
                "remote import `{requested}` from `{}` is missing a content hash",
                importing_file.display()
            ),
            hint: Some(format!(
                "remote Corvid imports must use `hash:sha256:<digest>`; refusing to fetch `{url}` without a pin"
            )),
            code: "E0333",
        }],
        ModuleLoadError::RemoteFetchError {
            importing_file,
            requested,
            url,
            message,
        } => vec![Diagnostic {
            origin: None,
            span: top,
            message: format!(
                "failed to fetch remote import `{requested}` from `{}`",
                importing_file.display()
            ),
            hint: Some(format!("remote `{url}` failed before verification: {message}")),
            code: "E0334",
        }],
        ModuleLoadError::PackageLockMissing {
            importing_file,
            requested,
        } => vec![Diagnostic {
            origin: None,
            span: top,
            message: format!(
                "package import `{requested}` from `{}` is not locked",
                importing_file.display()
            ),
            hint: Some(
                "add a `Corvid.lock` entry with uri, url, and sha256 before importing packages"
                    .into(),
            ),
            code: "E0335",
        }],
        ModuleLoadError::PackageLockError {
            importing_file,
            requested,
            message,
        } => vec![Diagnostic {
            origin: None,
            span: top,
            message: format!(
                "failed to read package lock `{requested}` for `{}`",
                importing_file.display()
            ),
            hint: Some(message),
            code: "E0336",
        }],
        ModuleLoadError::PackageNotLocked {
            importing_file,
            requested,
            lockfile,
        } => vec![Diagnostic {
            origin: None,
            span: top,
            message: format!(
                "package import `{requested}` from `{}` is missing from the lockfile",
                importing_file.display()
            ),
            hint: Some(format!(
                "add `[[package]] uri = \"{requested}\"` to `{}` with a reviewed URL and sha256",
                lockfile
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "Corvid.lock".to_string())
            )),
            code: "E0337",
        }],
        ModuleLoadError::Cycle { cycle } => {
            let path = cycle
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(" -> ");
            vec![Diagnostic {
                origin: None,
                span: top,
                message: format!("cyclic Corvid import graph: {path}"),
                hint: Some(
                    "break the cycle by moving shared declarations into a third module".into(),
                ),
            code: "E0338",
        }]
        }
    }
}
