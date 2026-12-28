//! The native backend holds a `Refused` as an ordinary record.
//!
//! `Type.field.check(value)` answers `Err(Refused)` when the value breaks
//! the field's rule. The interpreter holds a `Refused` as a record of four
//! strings under the reserved `REFUSED_TYPE_ID`, with the fields
//! `corvid_types::refused_fields` lists, in that order. Rewriting the type
//! into that record once, before ownership analysis, lets every native
//! record mechanism apply unchanged: field reads, reference counting,
//! equality, printing and JSON encoding.

use corvid_ir::{IrFile, IrType};
use corvid_types::{Type, REFUSED_TYPE_ID};

/// Rewrite every `Refused` in `ir` as its record, and declare the record
/// when the program mentions one.
pub(crate) fn represent_refused_as_record(ir: &mut IrFile) {
    let mut mentioned = false;
    corvid_ir::for_each_compiled_type_mut(ir, &mut |slot| {
        mentioned |= slot.replace_within(&mut |ty| {
            if matches!(ty, Type::Refused) {
                *ty = Type::Struct(REFUSED_TYPE_ID);
                true
            } else {
                false
            }
        });
    });
    if mentioned && !ir.types.iter().any(|ty| ty.id == REFUSED_TYPE_ID) {
        ir.types.push(refused_record());
    }
}

/// The record declaration native code uses for `Refused`, the one the
/// public JSON mapping defines.
pub fn refused_record() -> IrType {
    corvid_public_json::refused_decl()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_has_the_interpreter_s_fields_in_order() {
        let names: Vec<String> = refused_record().fields.iter().map(|f| f.name.clone()).collect();
        let expected: Vec<String> = corvid_types::refused_fields().iter().map(|(name, _)| name.to_string()).collect();
        assert_eq!(names, expected);
    }
}
