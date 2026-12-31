//! The models a program declares, in its own file and in every module it
//! imports: the one lookup a bound reads a model's `max_tokens:` and its
//! price by.

use super::CostImports;
use corvid_ast::{Decl, File, ModelDecl};

/// Every model the program of `file` declares, its own first and then its
/// modules' in the order of their paths, each name once. A model is one
/// name across a program: two files may declare one name only as the same
/// model (`E0341`), and the runtime finds a call's model by that name
/// alone, so the first declaration is the model the call reaches.
pub fn program_models<'a>(file: &'a File, imports: Option<&CostImports<'a>>) -> Vec<&'a ModelDecl> {
    let mut modules: Vec<_> = imports.map(|imports| imports.all_modules.values().collect()).unwrap_or_default();
    modules.sort_by(|a, b| a.path.cmp(&b.path));
    let mut found: Vec<&ModelDecl> = Vec::new();
    for file in std::iter::once(file).chain(modules.into_iter().map(|module| module.file.as_ref())) {
        for decl in &file.decls {
            if let Decl::Model(model) = decl {
                if found.iter().all(|known| known.name.name != model.name.name) {
                    found.push(model);
                }
            }
        }
    }
    found
}

/// The model the program of `file` declares under `name`.
pub(super) fn program_model<'a>(file: &'a File, imports: Option<&CostImports<'a>>, name: &str) -> Option<&'a ModelDecl> {
    program_models(file, imports).into_iter().find(|model| model.name.name == name)
}
