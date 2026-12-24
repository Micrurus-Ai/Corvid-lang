//! Source-to-IR compile path.
//!
//! `compile_to_ir_with_config_at_path` is the production entry —
//! it walks the import graph through `typecheck_driver_file`.
//! `compile_to_ir_with_config` is the embedded variant for callers
//! that have only a string. `compile_to_ir` is the no-config
//! convenience wrapper. All three return either the lowered
//! `IrFile` or every diagnostic the frontend produced.

use std::path::Path;

use corvid_ast::File;
use corvid_ir::IrFile;
use corvid_resolve::{resolve, ModuleResolution, Resolved};
use corvid_syntax::{lex, parse_file};
use corvid_types::{typecheck_with_config, Checked, CorvidConfig};

use crate::diagnostic::Diagnostic;

use super::{lower_driver_file, typecheck_driver_file};

/// Compile a source string to IR. Returns the IR or the full
/// diagnostic list.
pub fn compile_to_ir(source: &str) -> Result<IrFile, Vec<Diagnostic>> {
    compile_to_ir_with_config(source, None)
}

/// Compile a file-backed source string to IR with module-aware
/// import resolution. Production paths that have a real `.cor`
/// path should use this instead of [`compile_to_ir_with_config`].
pub fn compile_to_ir_with_config_at_path(
    source: &str,
    source_path: &Path,
    config: Option<&CorvidConfig>,
) -> Result<IrFile, Vec<Diagnostic>> {
    compile_program_at_path(source, source_path, config).map(|program| program.ir)
}

/// [`compile_to_ir_with_config_at_path`] for a run whose Python calls are
/// all answered from a recording: a Python file the program imports by path
/// may be gone.
pub fn compile_to_ir_for_replay_at_path(
    source: &str,
    source_path: &Path,
    config: Option<&CorvidConfig>,
) -> Result<IrFile, Vec<Diagnostic>> {
    compile_program(source, source_path, config, super::PythonFiles::MayBeMissing).map(|program| program.ir)
}

/// A file compiled through the module-aware pipeline, with what the
/// compiler knew about it on the way to IR. The REPL reads the checked
/// types of its turn's locals and the module graph its imports built.
pub struct CompiledProgram {
    pub file: File,
    pub resolved: Resolved,
    pub checked: Checked,
    pub modules: Option<ModuleResolution>,
    pub ir: IrFile,
}

/// [`compile_to_ir_with_config_at_path`], keeping the parsed, resolved
/// and checked program beside its IR.
pub fn compile_program_at_path(
    source: &str,
    source_path: &Path,
    config: Option<&CorvidConfig>,
) -> Result<CompiledProgram, Vec<Diagnostic>> {
    compile_program(source, source_path, config, super::PythonFiles::Needed)
}

fn compile_program(
    source: &str,
    source_path: &Path,
    config: Option<&CorvidConfig>,
    python_files: super::PythonFiles,
) -> Result<CompiledProgram, Vec<Diagnostic>> {
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let tokens = match lex(source) {
        Ok(t) => t,
        Err(errs) => {
            diagnostics.extend(errs.into_iter().map(Diagnostic::from));
            return Err(diagnostics);
        }
    };
    let (file, parse_errs) = parse_file(&tokens);
    diagnostics.extend(parse_errs.into_iter().map(Diagnostic::from));
    let syntax_errors = diagnostics.len();
    let resolved = crate::modules::resolve_at_path(&file, source_path, &|_| None);
    diagnostics.extend(resolved.errors.iter().map(|e| Diagnostic::from_resolve(e, source)));
    let typechecked = typecheck_driver_file(&file, &resolved, source_path, config);
    diagnostics.extend(typechecked.diagnostics);
    diagnostics.extend(
        typechecked
            .result
            .checked
            .errors
            .iter()
            .cloned()
            .map(Diagnostic::from),
    );
    super::syntax_errors_alone(&mut diagnostics, syntax_errors, source);
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    let (ir, _notes) = super::lower_driver_file_with_notes(&file, &resolved, &typechecked.result, Some(source_path), source, python_files)?;
    let typechecked = typechecked.result;
    Ok(CompiledProgram {
        file,
        resolved,
        checked: typechecked.checked,
        modules: typechecked.modules,
        ir,
    })
}

/// IR-lowering variant that consumes an explicit `corvid.toml`
/// config so user-defined effect dimensions are visible to the
/// type checker.
pub fn compile_to_ir_with_config(
    source: &str,
    config: Option<&CorvidConfig>,
) -> Result<IrFile, Vec<Diagnostic>> {
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let tokens = match lex(source) {
        Ok(t) => t,
        Err(errs) => {
            diagnostics.extend(errs.into_iter().map(Diagnostic::from));
            return Err(diagnostics);
        }
    };
    let (file, parse_errs) = parse_file(&tokens);
    // A program that imports Corvid modules compiles as a file does, at a
    // path that names no file: `std:` imports resolve from the standard
    // library bundled with the compiler, and a relative import says it
    // needs the program's file.
    if super::has_corvid_imports(&file) {
        return compile_to_ir_with_config_at_path(source, crate::modules::no_file(), config);
    }
    diagnostics.extend(parse_errs.into_iter().map(Diagnostic::from));
    let syntax_errors = diagnostics.len();
    let resolved = resolve(&file);
    diagnostics.extend(resolved.errors.iter().map(|e| Diagnostic::from_resolve(e, source)));
    let checked = typecheck_with_config(&file, &resolved, config);
    diagnostics.extend(checked.errors.iter().cloned().map(Diagnostic::from));
    super::syntax_errors_alone(&mut diagnostics, syntax_errors, source);
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    // Lowered as a file-backed program is, so the checks that run after
    // lowering (local prompts, the priced `@budget`) hold here too: a source
    // with no path has no modules or model files to load.
    let typechecked = super::DriverTypecheck {
        checked,
        modules: None,
        schema_imports: std::collections::HashMap::new(),
        import_fingerprint: None,
        module_checked: std::collections::HashMap::new(),
        models: Default::default(),
        module_models: std::collections::HashMap::new(),
        config: config.cloned(),
    };
    lower_driver_file(&file, &resolved, &typechecked, None, source)
}
