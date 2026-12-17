//! The native backend holds a record from an imported file as an ordinary
//! record.
//!
//! The file that imports a record names it `ImportedStruct`: the record's
//! id in the merged program, with the file it came from, so a signature
//! can still say where the type was declared. Inside the imported file
//! the same record is a plain `Struct` with that same id, and both key
//! one entry of `ir.types`. Native code lays a record out, counts its
//! references and frees it from that entry alone; where it came from
//! changes none of it.
//!
//! Two spellings of one record meant every place that names a record had
//! to name both, and one that named only `Struct` was not refused: it was
//! silently wrong. A list of imported records picked no destructor for
//! its items, so the list was freed and the records in it were not.
//! Rewriting the type once, before ownership analysis, leaves native code
//! one spelling to handle.

use corvid_ir::IrFile;
use corvid_types::Type;

/// Rewrite every record named from an imported file in `ir` as the record
/// it is in the merged program.
pub(crate) fn represent_imported_records_as_records(ir: &mut IrFile) {
    corvid_ir::for_each_compiled_type_mut(ir, &mut |slot| {
        as_records(slot);
    });
}

/// Rewrite every imported record inside `ty`, at any depth.
fn as_records(ty: &mut Type) {
    ty.replace_within(&mut |ty| {
        let Type::ImportedStruct(imported) = ty else { return false };
        *ty = Type::Struct(imported.def_id);
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_resolve::DefId;
    use corvid_types::types::ImportedStructType;

    #[test]
    fn an_imported_record_inside_another_type_becomes_the_record_it_names() {
        let imported = Type::ImportedStruct(ImportedStructType {
            module_path: "lib.cor".into(),
            def_id: DefId(41),
            name: "Field".into(),
        });
        let mut ty = Type::Map(Box::new(Type::String), Box::new(Type::List(Box::new(Type::Option(Box::new(imported))))));
        as_records(&mut ty);
        let record = Type::Struct(DefId(41));
        assert_eq!(ty, Type::Map(Box::new(Type::String), Box::new(Type::List(Box::new(Type::Option(Box::new(record)))))));
    }
}
