//! A type's name for a message, with each declared record and sum type
//! named as the program declares it: `List<Note>`, never `List<struct>`.
//!
//! The checker names types through its declarations
//! (`Checker::type_name`); the interpreter and code generators hold the
//! lowered declarations instead, and name types through these. Both render
//! with `Type::display_name_with`, the one renderer of a type.

use crate::types::{IrFile, IrType};
use corvid_resolve::DefId;
use corvid_types::Type;
use std::collections::HashMap;

/// `ty` named among the declarations `types`.
pub fn type_name_among<'a>(types: impl IntoIterator<Item = &'a IrType>, ty: &Type) -> String {
    let names: HashMap<DefId, &str> = types.into_iter().map(|decl| (decl.id, decl.name.as_str())).collect();
    ty.display_name_with(&|id| names.get(&id).map(|name| name.to_string()))
}

impl IrFile {
    /// `ty` named as this program declares it.
    pub fn type_name(&self, ty: &Type) -> String {
        type_name_among(&self.types, ty)
    }
}

#[cfg(test)]
mod tests {
    use crate::lower;
    use corvid_resolve::resolve;
    use corvid_syntax::{lex, parse_file};
    use corvid_types::{typecheck, Type};

    #[test]
    fn a_declared_record_is_named_as_declared() {
        let src = "type Note:\n    text: String\n\nagent main(n: Note) -> List<Note>:\n    return [n]\n";
        let (file, _) = parse_file(&lex(src).unwrap());
        let resolved = resolve(&file);
        let checked = typecheck(&file, &resolved);
        let ir = lower(&file, &resolved, &checked);
        let note = ir.agents[0].params[0].ty.clone();
        assert_eq!(ir.type_name(&note), "Note");
        assert_eq!(ir.type_name(&Type::List(Box::new(note.clone()))), "List<Note>");
        assert_eq!(ir.type_name(&Type::Option(Box::new(Type::Int))), "Option<Int>");
        assert_eq!(note.display_name(), "struct", "without declarations a record is unnamed");
        // A function type reads as the source writes it, its records named.
        let render = Type::Function { params: vec![Type::String, Type::Int], ret: Box::new(note.clone()), effect: corvid_ast::Effect::Safe, has_effects: false };
        assert_eq!(ir.type_name(&render), "(String, Int) -> Note");
        let nothing = Type::Function { params: vec![], ret: Box::new(Type::Nothing), effect: corvid_ast::Effect::Safe, has_effects: false };
        assert_eq!(nothing.display_name(), "() -> Nothing");
    }
}
