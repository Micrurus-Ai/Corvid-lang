//! The declaration a type names, whichever file declared it.
//!
//! A record or sum type of the program's own file is `Type::Struct`; one
//! brought in from another file keeps the module it came from, as
//! `Type::ImportedStruct`, in the root file's signatures. Lowering gives
//! both an id in the one merged table of declarations, so whoever needs
//! the declaration looks it up here and never by matching `Type::Struct`
//! alone: code that did treated every imported type as a type with no
//! declaration (a prompt's reply schema described one as "some object",
//! market readiness item 665).

use std::collections::HashMap;

use corvid_resolve::DefId;
use corvid_types::Type;

use crate::types::IrType;

/// The id `ty` has in the lowered program's table of declarations, when
/// `ty` is a declared record or sum type.
pub fn declared_type_id(ty: &Type) -> Option<DefId> {
    match ty {
        Type::Struct(id) => Some(*id),
        Type::ImportedStruct(imported) => Some(imported.def_id),
        _ => None,
    }
}

/// The declaration of `ty` among `types_by_id`, when `ty` is a declared
/// record or sum type the table holds.
pub fn declared_type<'a>(ty: &Type, types_by_id: &HashMap<DefId, &'a IrType>) -> Option<&'a IrType> {
    types_by_id.get(&declared_type_id(ty)?).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ast::Span;
    use corvid_types::types::ImportedStructType;

    #[test]
    fn an_imported_type_names_the_declaration_a_type_of_this_file_does() {
        let genre = IrType { id: DefId(7), name: "Genre".into(), fields: Vec::new(), variants: Vec::new(), span: Span::new(0, 0) };
        let types: HashMap<DefId, &IrType> = HashMap::from([(genre.id, &genre)]);
        let imported = Type::ImportedStruct(ImportedStructType { module_path: "kinds.cor".into(), def_id: DefId(7), name: "Genre".into() });
        assert_eq!(declared_type(&Type::Struct(DefId(7)), &types).map(|ty| ty.name.as_str()), Some("Genre"));
        assert_eq!(declared_type(&imported, &types).map(|ty| ty.name.as_str()), Some("Genre"));
        assert!(declared_type(&Type::Struct(DefId(8)), &types).is_none());
        assert!(declared_type(&Type::Int, &types).is_none());
        assert_eq!(declared_type_id(&Type::List(Box::new(imported))), None, "a list is not a declaration");
    }
}
