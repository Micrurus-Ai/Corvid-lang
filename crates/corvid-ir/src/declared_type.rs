//! The declaration a type names, whichever file declared it.
//!
//! Lowering gives every record and sum type an id in the one merged table
//! of declarations and names each `Type::Struct`, whichever file declared
//! it. Before it did, a type the root file imported kept a spelling of its
//! own, `Type::ImportedStruct`, which the checker's types still use, and
//! code that matched only the first treated it as a type with no
//! declaration. Whoever needs the declaration looks it up here, which
//! reads both.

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
