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

use corvid_ast::{Decl, File, Span};
use corvid_resolve::{ModuleResolution, Resolved};
use corvid_types::{
    typecheck_with_models, Checked, CorvidConfig, ModelTable,
};

use corvid_ir::{lower_with_modules, IrFile};

use crate::diagnostic::Diagnostic;
use crate::modules::{corvid_imports, resolve_module_graph, ModuleLoadError};
pub(crate) use python_files::PythonFiles;
pub use python_files::{python_files_imported_by, python_project_root};

mod abi;
mod contract_types;
mod compile;
mod connector_names;
#[cfg(test)]
mod cost_plan_tests;
mod constant_calls;
mod ir;
mod local_prompts;
mod priced_budgets;
mod model_imports;
mod python_files;
mod python_functions;
mod unreported_load_errors;

pub use abi::{compile_to_abi_with_config, compile_to_application_contract_and_plan, compile_to_application_contract_priced, compile_to_application_contract_with_config};
pub(crate) use abi::compile_to_application_contract_with_sources;
pub use compile::{
    analyze_with_config_at_path, analyze_with_open_sources, compile, compile_checked_at_path,
    compile_with_config, CompileResult,
};
pub use ir::{
    compile_program_at_path, compile_to_ir, compile_to_ir_for_replay_at_path, compile_to_ir_with_config,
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
    /// The model files each imported module imports, by the module's path.
    pub(crate) module_models: HashMap<PathBuf, ModelTable>,
    /// The project's `corvid.toml`, for the checks that run after lowering
    /// with the same effects and imports the checker used.
    pub(crate) config: Option<CorvidConfig>,
}

pub(crate) struct DriverTypecheckOutcome {
    pub result: DriverTypecheck,
    pub diagnostics: Vec<Diagnostic>,
}

/// Keep the syntax errors, and of what was reported after them drop only
/// what follows from them. `syntax_errors` is how many of `diagnostics`
/// came from the lexer and parser; they are first in the list.
///
/// A declaration that does not parse is left out of the program, so the
/// checks that run next report its uses as undefined names, wrong
/// argument counts and unknown fields. Those errors are consequences:
/// they go when the syntax error is fixed, and shown beside it they send
/// the reader to lines that are not wrong. So an error is dropped when it
/// lies in a declaration that holds a syntax error, or names one. Any
/// other error is a mistake of its own and is shown, so a file with a
/// syntax error is not fixed one round at a time (readiness 193).
pub(crate) fn syntax_errors_alone(diagnostics: &mut Vec<Diagnostic>, syntax_errors: usize, source: &str) {
    if syntax_errors == 0 {
        return;
    }
    let broken = broken_declarations(source, diagnostics[..syntax_errors].iter().map(|d| d.span.start));
    let mut index = 0;
    diagnostics.retain(|diagnostic| {
        index += 1;
        index <= syntax_errors || !broken.iter().any(|declaration| declaration.touches(diagnostic))
    });
}

/// Drop the warnings that follow from a syntax error: those that lie in a
/// declaration that holds one, or name it. `syntax_errors` are the lexer's
/// and parser's errors. A line that did not parse is left out of its
/// declaration, so a parameter read only on that line is reported as never
/// used, and it is used. Warnings anywhere else are kept. The rule is the
/// one [`syntax_errors_alone`] keeps for errors, from the same declarations.
pub(crate) fn warnings_beside_syntax_errors(warnings: &mut Vec<Diagnostic>, syntax_errors: &[Diagnostic], source: &str) {
    if syntax_errors.is_empty() || warnings.is_empty() {
        return;
    }
    let broken = broken_declarations(source, syntax_errors.iter().map(|d| d.span.start));
    warnings.retain(|warning| !broken.iter().any(|declaration| declaration.touches(warning)));
}

/// The warnings a checked program shows: the checker's, without those that
/// follow from a syntax error. `corvid check` and `corvid build` both read
/// them here, so a build shows what a check shows.
pub(crate) fn program_warnings(checked: &Checked, syntax_errors: &[Diagnostic], source: &str) -> Vec<Diagnostic> {
    let mut warnings: Vec<Diagnostic> = checked.warnings.iter().cloned().map(Diagnostic::from).collect();
    warnings_beside_syntax_errors(&mut warnings, syntax_errors, source);
    warnings
}

/// A top-level declaration that holds a syntax error: where its text is,
/// and the name it declares, when it declares one.
struct BrokenDeclaration {
    start: usize,
    end: usize,
    name: Option<String>,
}

impl BrokenDeclaration {
    /// Whether `diagnostic` follows from this declaration not parsing: it
    /// lies in the declaration's text, or names what it declares. One from
    /// an imported module does neither: its offset is into another file's
    /// text, and a module cannot name what its importer declares.
    fn touches(&self, diagnostic: &Diagnostic) -> bool {
        if diagnostic.origin.is_some() {
            return false;
        }
        if (self.start..self.end).contains(&diagnostic.span.start) {
            return true;
        }
        let Some(name) = &self.name else { return false };
        let quoted = format!("`{name}");
        diagnostic.message.match_indices(&quoted).any(|(at, _)| {
            let after = diagnostic.message[at + quoted.len()..].chars().next();
            !after.is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
    }
}

/// The top-level declarations of `source` that hold one of `errors`
/// (byte offsets). A declaration runs from its first unindented line, with
/// any `@` lines above it, to the next unindented line.
fn broken_declarations(source: &str, errors: impl Iterator<Item = usize>) -> Vec<BrokenDeclaration> {
    // Each unindented line that is not blank or a comment, by its offset.
    let mut tops: Vec<(usize, &str)> = Vec::new();
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        let text = line.trim_end();
        if !text.is_empty() && !text.starts_with([' ', '\t']) && !text.starts_with('#') {
            tops.push((offset, text));
        }
        offset += line.len();
    }
    let mut broken: Vec<BrokenDeclaration> = Vec::new();
    for error in errors {
        let Some(at) = tops.iter().rposition(|(start, _)| *start <= error) else { continue };
        // An `@` line belongs to the declaration below it.
        let mut first = at;
        while first > 0 && tops[first - 1].1.starts_with('@') {
            first -= 1;
        }
        let mut last = at;
        while tops[last].1.starts_with('@') && last + 1 < tops.len() {
            last += 1;
        }
        let start = tops[first].0;
        if broken.iter().any(|declaration| declaration.start == start) {
            continue;
        }
        let end = tops.get(last + 1).map_or(source.len(), |(next, _)| *next);
        broken.push(BrokenDeclaration { start, end, name: declared_name(tops[last].1) });
    }
    broken
}

/// The name a top-level line declares: `agent lend(...)` declares `lend`,
/// `public type Loan:` declares `Loan`.
fn declared_name(line: &str) -> Option<String> {
    let mut words = line.split(|c: char| c.is_whitespace() || c == '(' || c == ':' || c == '<').filter(|word| !word.is_empty());
    let mut keyword = words.next()?;
    if keyword == "public" {
        keyword = words.next()?;
    }
    let _ = keyword;
    let name = words.next()?;
    name.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_').then(|| name.to_string())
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
        if let Err(unreadable) = crate::config_loader::project_config_for(source_path) {
            model_diagnostics.push(Diagnostic::from(corvid_types::TypeError::new(
                corvid_types::TypeErrorKind::ConfigUnreadable { path: unreadable.shown_path(), message: unreadable.located_reason() },
                Span::new(0, 0),
            )));
        }
    }
    if has_corvid_imports(file) {
        let (mut modules, load_errors, digest) = resolve_module_graph(file, source_path, open_source);
        let mut diagnostics = model_diagnostics;
        // Every module's model files open before any file is checked, so a
        // signature read from a module is typed against the module's own
        // models wherever it is read.
        let (opened, opening_diagnostics) = open_module_models(&modules, config);
        let mut models = models;
        models.imported = imported_model_files(&opened);
        // The modules are checked before the root file, so what each one's
        // method calls reach is recorded where the root file's analyses
        // follow a call into it.
        let (module_checked, schema_imports, module_models, module_diagnostics) =
            typecheck_imported_modules(file, &modules, source_path, &models, opened, config, open_source, &load_errors);
        record_module_method_calls(&mut modules, &module_checked);
        let checked = check_imports(file, resolved, config, &modules, &models, &load_errors);
        diagnostics.extend(load_errors.into_iter().flat_map(module_load_error_diagnostics));
        diagnostics.extend(opening_diagnostics);
        diagnostics.extend(module_diagnostics);
        DriverTypecheckOutcome {
            result: DriverTypecheck {
                checked,
                modules: Some(modules),
                import_fingerprint: Some(digest),
                module_checked,
                schema_imports,
                models,
                module_models,
                config: config.cloned(),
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
                module_models: HashMap::new(),
                config: config.cloned(),
            },
            diagnostics: model_diagnostics,
        }
    }
}

pub(crate) fn lower_driver_file(
    file: &File,
    resolved: &Resolved,
    typechecked: &DriverTypecheck,
    source_path: Option<&std::path::Path>,
    source: &str,
) -> Result<IrFile, Vec<Diagnostic>> {
    lower_driver_file_with_notes(file, resolved, typechecked, source_path, source, PythonFiles::Needed).map(|(ir, _notes)| ir)
}

/// [`lower_driver_file`], with what the compiler has to say that is not an
/// error: a `@budget` it could not check, and a constant expression it left
/// for run time. Every command that compiles a program shows these with
/// its warnings.
pub(crate) fn lower_driver_file_with_notes(
    file: &File,
    resolved: &Resolved,
    typechecked: &DriverTypecheck,
    source_path: Option<&std::path::Path>,
    source: &str,
    python_files: PythonFiles,
) -> Result<(IrFile, Vec<Diagnostic>), Vec<Diagnostic>> {
    let mut ir = match &typechecked.modules {
        Some(modules) => lower_with_modules(
            file,
            resolved,
            &typechecked.checked,
            modules,
            &typechecked.module_checked,
            Some(source),
        ),
        None => corvid_ir::lower_from_source(file, resolved, &typechecked.checked, source),
    };
    ir.import_fingerprint = typechecked.import_fingerprint;
    // A native binary names the line of a run-time error from these.
    ir.line_starts = corvid_ir::line_starts_of(source);
    // The text each file was compiled from, so a failed call's place is
    // shown from it on both engines.
    ir.sources = source_path.and_then(|path| {
        let project = crate::config_loader::project_dir_for(path)?;
        let shown = |file: &std::path::Path, text: &str| corvid_ir::ShownSource { shown: crate::config_loader::shown_path(&project, file), text: text.to_string() };
        let modules = typechecked
            .modules
            .iter()
            .flat_map(|modules| modules.all_modules.values())
            .map(|module| (module.path.clone(), shown(&module.path, &module.source)))
            .collect();
        Some(std::sync::Arc::new(corvid_ir::ProgramSources { root: shown(path, source), modules, project: project.clone() }))
    });
    // Native code keys a module's models by its path from here (NL-6), and
    // a job names an imported agent by it. A file named without a folder
    // (`app.cor`) has the empty path as its parent, which is the current
    // directory: the empty path names no directory, so no module path is
    // found under it.
    ir.root_dir = source_path
        .and_then(|path| path.parent())
        .map(|dir| if dir.as_os_str().is_empty() { std::path::Path::new(".") } else { dir })
        .map(|dir| dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf()));
    ir.source_path = source_path.map(|path| path.canonicalize().unwrap_or_else(|_| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())));
    // Each model import carries the file the driver opened (B51), so the
    // run uses the same model or tokenizer the program was checked against.
    for import in &mut ir.imports {
        if let (corvid_ir::IrImportSource::Model, Some(alias)) = (&import.source, &import.alias) {
            let models = match &import.declared_in {
                None => Some(&typechecked.models),
                Some(module) => typechecked.module_models.get(module),
            };
            import.model = models.and_then(|models| models.get(alias)).cloned();
        }
    }
    python_files::attach(&mut ir, source_path);
    let mut diagnostics = python_files::diagnostics(file, source_path, typechecked.modules.as_ref(), python_files);
    diagnostics.extend(local_prompts::local_prompt_diagnostics(&ir, &typechecked.checked.local_prompts, &typechecked.models, None));
    // A module's prompts are checked against the module's own models, and
    // their errors shown in the module's file.
    if let Some(modules) = &typechecked.modules {
        for module in modules.all_modules.values() {
            let (Some(checked), Some(models)) = (typechecked.module_checked.get(&module.path), typechecked.module_models.get(&module.path)) else {
                continue;
            };
            diagnostics.extend(
                local_prompts::local_prompt_diagnostics(&ir, &checked.local_prompts, models, Some(&module.path))
                    .into_iter()
                    .map(|diagnostic| Diagnostic { origin: Some((module.path.clone(), module.source.clone())), ..diagnostic }),
            );
        }
    }
    let budgets = priced_budgets::priced_budget_diagnostics(file, resolved, typechecked, &ir);
    diagnostics.extend(budgets.errors);
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    // Last, on a program with nothing else wrong: what its constant
    // expressions that call a calc do (calcs at compile time).
    let constants = constant_calls::evaluate_constant_calls(&ir, source);
    if constants.errors.is_empty() {
        constant_calls::mark_rules_that_refuse_empty_text(&mut ir);
        // A budget the compiler could not check is said with the notes,
        // which every command and the editor show as warnings.
        let not_in_python = python_functions::not_in_their_file(file, source_path, typechecked.modules.as_ref());
        Ok((ir, budgets.warnings.into_iter().chain(constants.notes).chain(not_in_python).collect()))
    } else {
        Err(constants.errors)
    }
}

/// Each imported module's model files, opened relative to the module's
/// file, and the errors opening them, shown in the module.
fn open_module_models(modules: &ModuleResolution, config: Option<&CorvidConfig>) -> (HashMap<PathBuf, ModelTable>, Vec<Diagnostic>) {
    let mut opened = HashMap::new();
    let mut diagnostics = Vec::new();
    let mut loaded = modules.all_modules.values().collect::<Vec<_>>();
    loaded.sort_by(|a, b| a.path.cmp(&b.path));
    for module in loaded {
        if !model_imports::has_model_imports(&module.file) {
            continue;
        }
        let (models, errors) = model_imports::load_model_imports(&module.file, &module.path, config);
        diagnostics.extend(errors.into_iter().map(|diagnostic| Diagnostic {
            origin: Some((module.path.clone(), module.source.clone())),
            ..diagnostic
        }));
        opened.insert(module.path.clone(), models);
    }
    (opened, diagnostics)
}

/// The model files each module opened, as a checker reads them through
/// [`ModelTable::imported_by`].
fn imported_model_files(opened: &HashMap<PathBuf, ModelTable>) -> HashMap<PathBuf, HashMap<String, corvid_types::LoadedModel>> {
    opened.iter().map(|(path, table)| (path.clone(), table.models.clone())).collect()
}

fn typecheck_imported_modules(
    root_file: &corvid_ast::File,
    modules: &ModuleResolution,
    root_path: &Path,
    root_models: &ModelTable,
    mut opened: HashMap<PathBuf, ModelTable>,
    config: Option<&CorvidConfig>,
    open_source: &dyn Fn(&Path) -> Option<Vec<u8>>,
    program_load_errors: &[ModuleLoadError],
) -> (HashMap<PathBuf, Checked>, HashMap<PathBuf, contract_types::Imports>, HashMap<PathBuf, ModelTable>, Vec<Diagnostic>) {
    let mut schema_imports = HashMap::new();
    let mut checked_by_path = HashMap::new();
    let mut models_by_path = HashMap::new();
    let mut diagnostics = Vec::new();
    let mut loaded = modules.all_modules.values().collect::<Vec<_>>();
    loaded.sort_by(|a, b| a.path.cmp(&b.path));
    // Each declared model's name, the file that declares it and what it
    // declares, starting with the root file's.
    let mut declared_models: HashMap<String, (PathBuf, String)> = root_file_models(root_file, root_path);
    // Each program-wide model name, an embedding model's,
    // and the file that imports it.
    let mut program_wide_models: HashMap<String, PathBuf> = root_models
        .models
        .iter()
        .filter(|(_, model)| named_across_the_program(model).is_some())
        .map(|(alias, _)| (alias.clone(), root_path.to_path_buf()))
        .collect();

    // Each module's own models, and what is said about it before it is
    // checked, by path.
    let mut module_models_by_path: HashMap<PathBuf, ModelTable> = HashMap::new();
    let mut said_before: HashMap<PathBuf, Vec<Diagnostic>> = HashMap::new();
    for module in loaded.iter().copied() {
        let mut diagnostics = Vec::new();
        diagnostics.extend(module.resolved.errors.iter().map(|err| Diagnostic {
            origin: Some((module.path.clone(), module.source.clone())),
            ..Diagnostic::from_resolve(err, &module.source)
        }));
        // Each module's calls are typed against its own model files, opened
        // relative to its file by `open_module_models`, and it reads the
        // modules it imports with theirs.
        let mut module_models = opened.remove(&module.path).unwrap_or_default();
        module_models.imported = root_models.imported.clone();
        // A declared model is known by its name across the program too: its
        // agents call it, prompts route to it and its vectors are typed by
        // it, so two files may declare one name only as the same model.
        for decl in &module.file.decls {
            if let Decl::Model(model) = decl {
                let shape = model_shape(model);
                match declared_models.get(&model.name.name) {
                    Some((first, first_shape)) if *first_shape != shape && *first != module.path => diagnostics.push(Diagnostic {
                        origin: Some((module.path.clone(), module.source.clone())),
                        span: model.name.span,
                        message: format!(
                            "the model name `{}` is also declared, differently, by `{}`; a model is known by its name across the program",
                            model.name.name,
                            first.display()
                        ),
                        hint: Some("declare it once and import it, or give one of them another name".into()),
                        code: "E0341",
                    }),
                    Some(_) => {}
                    None => {
                        declared_models.insert(model.name.name.clone(), (module.path.clone(), shape));
                    }
                }
            }
        }
        // An embedding model's vectors are known by its name
        // (`Embedding<minilm>`), one name across the whole program, so two
        // imports may not give one the same name. Every other model is its
        // module's own: a language model a module imports answers only that
        // module's prompts.
        for decl in &module.file.decls {
            if let Decl::Import(import) = decl {
                let Some(alias) = import.alias.as_ref().map(|a| a.name.as_str()) else { continue };
                let Some((kind, why)) = module_models.get(alias).and_then(named_across_the_program) else {
                    continue;
                };
                match program_wide_models.insert(alias.to_string(), module.path.clone()) {
                    Some(first) if first != module.path => diagnostics.push(Diagnostic {
                        origin: Some((module.path.clone(), module.source.clone())),
                        span: import.span,
                        message: format!(
                            "the {kind} name `{alias}` is also imported by `{}`; {why}, which is one name across the program",
                            first.display()
                        ),
                        hint: Some(format!("import one of them under another name, such as `as {alias}_{}`", module.path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("module"))),
                        code: "E0339",
                    }),
                    _ => {}
                }
            }
        }
        said_before.insert(module.path.clone(), diagnostics);
        module_models_by_path.insert(module.path.clone(), module_models);
    }
    // A connector and its operations are known by their names across the
    // program, as a model is (E0345).
    for (path, clash) in connector_names::connector_name_clashes(root_file, root_path, &loaded) {
        said_before.entry(path).or_default().push(clash);
    }

    // Each module is checked once, after the modules it imports, with what
    // their method calls reach recorded, so its analyses follow a method
    // called in one of them.
    let mut said_in_check: HashMap<PathBuf, Vec<Diagnostic>> = HashMap::new();
    let mut method_calls = HashMap::new();
    for path in modules.modules_in_import_order() {
        let Some(module) = modules.all_modules.get(&path) else { continue };
        let module_models = module_models_by_path.remove(&module.path).unwrap_or_default();
        // Every module finds its packages through the program's lock and
        // package cache, as the program's walk loaded them. A module in a
        // folder with a `Corvid.lock` of its own is still checked against
        // the package the program runs, and a remote module (a package's
        // file) has no folder of its own to find a lock in.
        let (mut module_resolution, load_errors, _) =
            crate::modules::resolve_module_graph_in_program(&module.file, &module.path, root_path, open_source);
        module_resolution.record_method_calls(&method_calls);
        // This walk gives the module its own alias scope. The program's walk
        // already reported the load errors it met throughout the graph; one
        // only this walk met is reported here, because the check below
        // leaves out the "unknown alias" error of a module that did not load.
        said_before
            .entry(module.path.clone())
            .or_default()
            .extend(unreported_load_errors::unreported_load_errors(
                program_load_errors,
                load_errors.clone(),
                &(module.path.clone(), module.source.clone()),
            ));
        let checked = if has_corvid_imports(&module.file) {
            schema_imports.insert(module.path.clone(), contract_types::Imports::from(&module_resolution));
            check_imports(&module.file, &module.resolved, config, &module_resolution, &module_models, &load_errors)
        } else {
            typecheck_with_models(&module.file, &module.resolved, config, None, &module_models)
        };
        said_in_check.insert(
            module.path.clone(),
            checked
                .errors
                .iter()
                .cloned()
                .map(|err| {
                    let mut diagnostic = Diagnostic::from(err);
                    diagnostic.origin = Some((module.path.clone(), module.source.clone()));
                    diagnostic
                })
                .collect(),
        );
        method_calls.insert(module.path.clone(), std::sync::Arc::new(checked.method_calls.clone()));
        checked_by_path.insert(module.path.clone(), checked);
        if !module_models.models.is_empty() {
            models_by_path.insert(module.path.clone(), module_models);
        }
    }

    // What is said about each module, in the order of their paths.
    for module in loaded {
        diagnostics.extend(said_before.remove(&module.path).unwrap_or_default());
        diagnostics.extend(said_in_check.remove(&module.path).unwrap_or_default());
    }

    (checked_by_path, schema_imports, models_by_path, diagnostics)
}

/// Record, in `modules`, what the method calls of each module checked in
/// `checked` reach, so the analyses that follow a call into one of them
/// follow a method called there. A module of `modules` not in `checked` is
/// left unrecorded, and the checker checks it itself.
fn record_module_method_calls(modules: &mut ModuleResolution, checked: &HashMap<PathBuf, Checked>) {
    let tables = checked
        .iter()
        .map(|(path, checked)| (path.clone(), std::sync::Arc::new(checked.method_calls.clone())))
        .collect();
    modules.record_method_calls(&tables);
}

pub(crate) fn has_corvid_imports(file: &File) -> bool {
    corvid_imports(file).next().is_some()
}

/// An import that could not load already explains why its alias is
/// absent. Keep errors for names the file never imported, even on the
/// same line. Work on typed errors before they become messages.
fn check_imports(
    file: &File,
    resolved: &Resolved,
    config: Option<&CorvidConfig>,
    modules: &ModuleResolution,
    models: &ModelTable,
    load_errors: &[ModuleLoadError],
) -> Checked {
    let mut checked = typecheck_with_models(file, resolved, config, Some(modules), models);
    if !load_errors.is_empty() {
        let missing: std::collections::HashSet<_> = corvid_imports(file)
            .filter_map(|import| import.alias.as_ref())
            .map(|alias| alias.name.as_str())
            .filter(|alias| modules.lookup(alias).is_none())
            .collect();
        checked.errors.retain(|error| {
            !matches!(&error.kind, corvid_types::TypeErrorKind::UnknownImportAlias { alias }
                if missing.contains(alias.as_str()))
        });
    }
    checked
}

pub(crate) fn module_load_error_diagnostics(error: ModuleLoadError) -> Vec<Diagnostic> {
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
        ModuleLoadError::ImportNeedsAFile { requested } => vec![Diagnostic {
            origin: None,
            span: top,
            message: format!(
                "import `{requested}` is found from the folder of the program's file, and this source was compiled with no file"
            ),
            hint: Some(format!(
                "compile the program from its file, as `corvid check app.cor` does, so `{requested}` is read from beside it; a `std:` import needs no file"
            )),
            code: "E0343",
        }],
        ModuleLoadError::PythonFileOutsideProject { requested, resolved, project } => vec![Diagnostic {
            origin: None,
            span: top,
            message: format!(
                "`import python \"{requested}\"` names `{}`, which is outside the project at `{}`",
                resolved.display(),
                project.display()
            ),
            hint: Some("move the Python file into the project, or install it as a package and import it by name".into()),
            code: "E0344",
        }],
    }
}

/// What kind of model is known by one name across the whole program, and
/// why: a language model, which prompts route to by name, and an embedding
/// model, whose vectors are named by it (`Embedding<minilm>`). `None` for a
/// model each module keeps to itself.
fn named_across_the_program(model: &corvid_types::LoadedModel) -> Option<(&'static str, &'static str)> {
    match model {
        corvid_types::LoadedModel::Embedder(_) => Some(("embedding model", "an embedding model's vectors are known by its name")),
        _ => None,
    }
}

/// What a model declaration says, without where it says it, so two files
/// declaring one model are told apart from two declaring different ones.
fn model_shape(model: &corvid_ast::ModelDecl) -> String {
    let mut fields: Vec<String> = model.fields.iter().map(|field| format!("{}={:?}", field.name.name, field.value)).collect();
    fields.sort();
    fields.join(";")
}

fn root_file_models(file: &corvid_ast::File, path: &Path) -> HashMap<String, (PathBuf, String)> {
    file.decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Model(model) => Some((model.name.name.clone(), (path.to_path_buf(), model_shape(model)))),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod what_follows_from_a_syntax_error {
    use super::*;

    fn at(start: usize, origin: Option<&str>) -> Diagnostic {
        let undefined_name = "E0201";
        Diagnostic {
            origin: origin.map(|path| (PathBuf::from(path), std::sync::Arc::new("agent helper() -> Int:\n    return missing\n".to_string()))),
            span: Span::new(start, start + 1),
            message: "undefined name `missing`".to_string(),
            hint: None,
            // Not written as a field with its value: a test reads each code this file writes that way.
            code: undefined_name,
        }
    }

    /// An error is dropped for lying in a declaration that did not parse
    /// only when it is in the same file. An imported module's error at an
    /// offset inside that declaration's text is a mistake of its own, in
    /// another file, and is kept.
    #[test]
    fn an_imported_modules_error_is_not_dropped_for_where_it_sits() {
        let source = "agent broken( -> Int:\n    return missing\n\nagent fine() -> Int:\n    return 1\n";
        let inside = source.find("return missing").expect("the line is there");
        let mut diagnostics = vec![at(13, None), at(inside, None), at(inside, Some("lib.cor"))];
        syntax_errors_alone(&mut diagnostics, 1, source);
        assert_eq!(diagnostics.len(), 2, "{:?}", diagnostics.iter().map(|d| d.origin.is_some()).collect::<Vec<_>>());
        assert!(diagnostics[1].origin.is_some(), "the imported module's error is the one kept");

        let mut warnings = vec![at(inside, None), at(inside, Some("lib.cor"))];
        warnings_beside_syntax_errors(&mut warnings, &[at(13, None)], source);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].origin.is_some(), "the imported module's warning is the one kept");
    }
}
