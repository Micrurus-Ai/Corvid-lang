//! Source-to-`CorvidAbi` compile path.
//!
//! `compile_to_abi_with_config` runs the full frontend (lex →
//! parse → resolve → typecheck → lower) plus the effect-registry
//! build needed by `corvid_abi::emit_abi`. Used by tools that need
//! to reason about a program's AI-safety surface (effects,
//! approval contracts, provenance, dispatch) without actually
//! emitting a library — notably `corvid trace-diff`, which
//! computes PR-level behavior deltas by comparing two
//! descriptors.

use corvid_ir::lower;
use corvid_resolve::resolve;
use corvid_syntax::{lex, parse_file};
use corvid_types::{typecheck_with_config, CorvidConfig};

use crate::diagnostic::Diagnostic;

/// Compile a source string all the way to a `CorvidAbi`
/// descriptor.
///
/// Caller-supplied `source_path_for_descriptor` goes into the
/// descriptor's `source_path` provenance field (forward-slash
/// normalised to keep Windows + Unix outputs byte-stable);
/// `generated_at` is the RFC3339 timestamp rendered into the
/// descriptor.
pub fn compile_to_abi_with_config(
    source: &str,
    source_path_for_descriptor: &str,
    generated_at: &str,
    config: Option<&CorvidConfig>,
) -> Result<corvid_abi::CorvidAbi, Vec<Diagnostic>> {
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
    // A program that imports Corvid modules is checked with them, as a
    // file is, at a path that names no file: its `std:` imports resolve
    // from the standard library bundled with the compiler, and a relative
    // import says it needs the program's file (as `compile` does).
    if super::has_corvid_imports(&file) {
        let path = crate::modules::no_file();
        let resolved = crate::modules::resolve_at_path(&file, path, &|_| None);
        diagnostics.extend(resolved.errors.iter().map(|e| Diagnostic::from_resolve(e, source)));
        let outcome = super::typecheck_with_sources(&file, &resolved, path, config, &|_| None);
        diagnostics.extend(outcome.diagnostics);
        diagnostics.extend(outcome.result.checked.errors.iter().cloned().map(Diagnostic::from));
        super::syntax_errors_alone(&mut diagnostics, syntax_errors, source);
        if !diagnostics.is_empty() {
            return Err(diagnostics);
        }
        let ir = super::lower_driver_file(&file, &resolved, &outcome.result, Some(path), source)?;
        return Ok(emit(&file, &resolved, &outcome.result.checked, &ir, source, source_path_for_descriptor, generated_at, config));
    }
    let resolved = resolve(&file);
    diagnostics.extend(resolved.errors.iter().map(|e| Diagnostic::from_resolve(e, source)));
    let checked = typecheck_with_config(&file, &resolved, config);
    diagnostics.extend(checked.errors.iter().cloned().map(Diagnostic::from));
    super::syntax_errors_alone(&mut diagnostics, syntax_errors, source);
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    let ir = lower(&file, &resolved, &checked);
    Ok(emit(&file, &resolved, &checked, &ir, source, source_path_for_descriptor, generated_at, config))
}

/// The descriptor of a checked and lowered program.
#[allow(clippy::too_many_arguments)]
fn emit(
    file: &corvid_ast::File,
    resolved: &corvid_resolve::Resolved,
    checked: &corvid_types::Checked,
    ir: &corvid_ir::IrFile,
    source: &str,
    source_path_for_descriptor: &str,
    generated_at: &str,
    config: Option<&CorvidConfig>,
) -> corvid_abi::CorvidAbi {
    let effect_decls = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            corvid_ast::Decl::Effect(effect) => Some(effect.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let effect_registry =
        corvid_types::EffectRegistry::from_decls_with_config(&effect_decls, config);
    corvid_abi::emit_abi(
        file,
        resolved,
        checked,
        ir,
        &effect_registry,
        &corvid_abi::EmitOptions {
            source_path: source_path_for_descriptor,
            source_text: source,
            compiler_version: env!("CARGO_PKG_VERSION"),
            generated_at,
        },
    )
}

/// Slice 51a — compile a source file to its Application Contract
/// (`app.corvid.json`). Shares the abi pipeline's front half
/// (lex → parse → resolve → typecheck → registry) and emits the
/// public HTTP + agent surface a frontend consumes. Returns the
/// contract on success, or the accumulated diagnostics.
pub fn compile_to_application_contract_with_config(
    source: &str,
    source_path_for_contract: &str,
    generated_at: &str,
    config: Option<&CorvidConfig>,
) -> Result<corvid_abi::app_contract::ApplicationContract, Vec<Diagnostic>> {
    compile_to_application_contract_with_sources(source, source_path_for_contract, generated_at, config, &|_| None, None).map(|(contract, _)| contract)
}

/// [`compile_to_application_contract_with_config`], priced with the
/// source's declared prices, with the plan that priced it: a built server
/// carries both, and its program prices the contract again with its
/// runtime's prices when it starts (`corvid_abi::contract_cost::reprice`).
pub fn compile_to_application_contract_and_plan(
    source: &str,
    source_path_for_contract: &str,
    generated_at: &str,
    config: Option<&CorvidConfig>,
) -> Result<(corvid_abi::app_contract::ApplicationContract, corvid_abi::contract_cost::ContractPlan), Vec<Diagnostic>> {
    compile_to_application_contract_with_sources(source, source_path_for_contract, generated_at, config, &|_| None, None)
}

/// [`compile_to_application_contract_with_config`], with each cost bound
/// priced by `price`, which adjusts the source's declared prices: `corvid
/// serve` gives the deployment's effective prices and default model, so the
/// contract it publishes prices a call as its runtime does (model prices
/// MP-4b).
pub fn compile_to_application_contract_priced(
    source: &str,
    source_path_for_contract: &str,
    generated_at: &str,
    config: Option<&CorvidConfig>,
    price: &dyn Fn(&mut corvid_abi::contract_cost::ContractPricing),
) -> Result<corvid_abi::app_contract::ApplicationContract, Vec<Diagnostic>> {
    compile_to_application_contract_with_sources(source, source_path_for_contract, generated_at, config, &|_| None, Some(price)).map(|(contract, _)| contract)
}

/// [`compile_to_application_contract_with_config`], with each imported
/// file read through `open_source` when it returns the file's bytes, and
/// from disk when it returns `None`. The change-impact question compiles
/// the last commit's version this way.
pub(crate) fn compile_to_application_contract_with_sources(
    source: &str,
    source_path_for_contract: &str,
    generated_at: &str,
    config: Option<&CorvidConfig>,
    open_source: &dyn Fn(&std::path::Path) -> Option<Vec<u8>>,
    price: Option<&dyn Fn(&mut corvid_abi::contract_cost::ContractPricing)>,
) -> Result<(corvid_abi::app_contract::ApplicationContract, corvid_abi::contract_cost::ContractPlan), Vec<Diagnostic>> {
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
    let resolved = crate::modules::resolve_at_path(&file, std::path::Path::new(source_path_for_contract), open_source);
    diagnostics.extend(resolved.errors.iter().map(|e| Diagnostic::from_resolve(e, source)));
    let outcome = super::typecheck_with_sources(
        &file,
        &resolved,
        std::path::Path::new(source_path_for_contract),
        config,
        open_source,
    );
    diagnostics.extend(outcome.diagnostics);
    let checked = &outcome.result.checked;
    diagnostics.extend(checked.errors.iter().cloned().map(Diagnostic::from));
    super::syntax_errors_alone(&mut diagnostics, syntax_errors, source);
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    let effect_decls = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            corvid_ast::Decl::Effect(effect) => Some(effect.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let effect_registry =
        corvid_types::EffectRegistry::from_decls_with_config(&effect_decls, config);
    // The reply schemas are measured from the program lowered as a build
    // lowers it, with its modules, before the contract adds imported types.
    let ir = super::lower_driver_file(&file, &resolved, &outcome.result, Some(std::path::Path::new(source_path_for_contract)), source)?;
    let mut file = file;
    super::contract_types::include_exchange_types(
        &mut file,
        outcome.result.modules.as_ref(),
        &outcome.result.schema_imports,
    );
    let cost_imports = outcome.result.modules.as_ref().map(|modules| corvid_types::CostImports::for_root(modules, config));
    let mut declared = corvid_abi::contract_cost::ContractPricing::declared(&file, cost_imports.as_ref());
    declared.count_reply_schemas(&ir);
    let mut pricing = declared.clone();
    match price {
        Some(price) => price(&mut pricing),
        None => super::priced_budgets::price_with_project(&mut pricing, config),
    }
    let (contract, mut plan) = corvid_abi::app_contract::emit_application_contract_and_plan(
        &file,
        &resolved,
        &checked,
        &effect_registry,
        &corvid_abi::app_contract::ContractOptions {
            source_path: source_path_for_contract,
            compiler_version: env!("CARGO_PKG_VERSION"),
            generated_at,
            pricing: Some(&pricing),
            cost_imports: cost_imports.as_ref(),
        },
    );
    // A server prices the contract with its own configuration when it
    // starts, over the source's prices alone: a price or a fallback this
    // project's `corvid.toml` gives is not carried into a deployment whose
    // file does not.
    plan.pricing = declared;
    Ok((contract, plan))
}
