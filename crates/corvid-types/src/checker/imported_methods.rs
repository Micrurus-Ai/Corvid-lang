//! What the method calls in each imported module reach, known before the
//! analyses follow a call into the module.
//!
//! A call written as a method, `account.drain()`, is resolved by the
//! checker from the receiver's type, and only the checker can do it. The
//! effect, cost and approval analyses follow a call into an imported module
//! and walk the module's bodies there, so they need the module's own
//! answer: [`corvid_resolve::ResolvedModule::method_calls`]. Without it, an
//! agent that reached a human-only or costly effect through a method in
//! another module escaped its caller's `@trust` and `@budget`.
//!
//! The driver checks every module once, in import order, and records each
//! answer before it checks the root file, so here nothing is left to do. A
//! caller that hands over a module graph nobody has checked (the
//! playground, the ABI verifier) gets each module checked here, once, in
//! import order, so the guarantee does not depend on who called.

use std::collections::HashMap;
use std::sync::Arc;

/// Record in `modules` what the method calls of every module reach,
/// checking each module still unrecorded once, in import order, as the
/// checker does before it follows a call into one. For a caller that reads
/// a module's effects outside a check (the module summary that
/// `corvid import-summary`, `corvid audit` and the package registry show),
/// so a method called in the module is followed there as the checker
/// follows it.
pub fn record_imported_method_calls(
    modules: &mut corvid_resolve::ModuleResolution,
    config: Option<&crate::config::CorvidConfig>,
) {
    if let Some(filled) = with_imported_method_calls(modules, config) {
        *modules = filled;
    }
}

/// `modules` with every module's method calls recorded, or `None` when
/// they all already are. Each module still unrecorded is checked once, in
/// import order, so the modules it imports are recorded before it is.
pub(super) fn with_imported_method_calls(
    modules: &corvid_resolve::ModuleResolution,
    config: Option<&crate::config::CorvidConfig>,
) -> Option<corvid_resolve::ModuleResolution> {
    if modules.all_modules.values().all(|module| module.method_calls.is_some()) {
        return None;
    }
    let mut filled = modules.clone();
    for path in modules.modules_in_import_order() {
        let Some(module) = filled.all_modules.get(&path).filter(|module| module.method_calls.is_none()).cloned() else {
            continue;
        };
        let Some(own) = filled.for_module(&path) else { continue };
        let checked = super::typecheck_with_config_and_modules(&module.file, &module.resolved, config, &own);
        filled.record_method_calls(&HashMap::from([(path, Arc::new(checked.method_calls))]));
    }
    Some(filled)
}
