//! The native backend holds a `Conflict<Row>` as an ordinary sum type.
//!
//! A table write that did not happen answers `Err(Changed(current))`,
//! `Err(Deleted)` or `Err(Taken(holder))`. The interpreter holds that
//! conflict as a variant of one reserved type, `CONFLICT_TYPE_ID`,
//! whatever the row. A native variant's field has one fixed type, so each
//! distinct row type gets its own sum type: the public JSON mapping's own
//! declaration (`corvid_public_json::conflict_decl`), under an id from
//! `corvid_types::CONFLICT_RECORD_IDS`. Rewriting the type once, before
//! ownership analysis, lets every native mechanism for a declared sum
//! type apply unchanged, as for `FailureKind`: building a case, `match`
//! on one, reference counting, and the decode plan the runtime builds a
//! conflict from.
//!
//! A pattern (`Changed(current)`) and a constructor call (`Taken(row)`)
//! keep naming the reserved id, because the IR writes them without the
//! row. Lowering asks [`sum_type_of`] which sum type they mean, with the
//! rewritten type of the value in hand.

use corvid_ir::{IrFile, IrType};
use corvid_resolve::DefId;
use corvid_types::{Type, CONFLICT_RECORD_IDS, CONFLICT_TYPE_ID};

/// Rewrite every `Conflict<Row>` in `ir` as its sum type, and declare one
/// per distinct row type. Which cases a conflict can be is not part of
/// its layout, so two conflicts over one row share a sum type.
pub(crate) fn represent_conflicts_as_sum_types(ir: &mut IrFile, written: &mut crate::written_types::WrittenTypes) {
    let mut rows: Vec<Type> = Vec::new();
    let mut as_written: Vec<Type> = Vec::new();
    corvid_ir::for_each_compiled_type_mut(ir, &mut |slot| {
        slot.replace_within(&mut |ty| {
            let Type::Conflict(row, _) = &*ty else { return false };
            let index = rows.iter().position(|seen| seen == row.as_ref()).unwrap_or_else(|| {
                rows.push(row.as_ref().clone());
                as_written.push(ty.clone());
                rows.len() - 1
            });
            *ty = Type::Struct(sum_type_id(index));
            true
        });
    });
    for (index, (row, as_written)) in rows.into_iter().zip(as_written).enumerate() {
        written.record(sum_type_id(index), as_written);
        ir.types.push(conflict_sum_type(sum_type_id(index), &row));
    }
}

/// The sum type a variant pattern or constructor means: the one `owner`
/// names, or, when it names the reserved conflict type, the one `value`
/// (the rewritten type of the value matched or built) is.
pub(crate) fn sum_type_of(owner: DefId, value: &Type) -> DefId {
    match value {
        Type::Struct(id) if owner == CONFLICT_TYPE_ID && CONFLICT_RECORD_IDS.contains(&id.0) => *id,
        _ => owner,
    }
}

fn sum_type_id(index: usize) -> DefId {
    let id = CONFLICT_RECORD_IDS.start + u32::try_from(index).expect("fewer row types than the band holds");
    assert!(CONFLICT_RECORD_IDS.contains(&id), "more distinct Conflict row types than the reserved band holds");
    DefId(id)
}

fn conflict_sum_type(id: DefId, row: &Type) -> IrType {
    IrType { id, ..corvid_public_json::conflict_decl(row) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_types::ConflictCase;

    #[test]
    fn each_row_type_gets_one_sum_type_with_the_interpreter_s_cases() {
        let sum = conflict_sum_type(sum_type_id(0), &Type::String);
        let names: Vec<&str> = sum.variants.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ConflictCase::ALL.map(ConflictCase::name));
        assert_eq!(sum.name, "Conflict");
        assert_eq!(sum.variants[ConflictCase::Changed.index() as usize].fields[0].ty, Type::String);
        assert!(sum.variants[ConflictCase::Deleted.index() as usize].fields.is_empty());
    }

    #[test]
    fn a_pattern_on_the_reserved_type_means_the_value_s_sum_type() {
        let id = sum_type_id(3);
        assert_eq!(sum_type_of(CONFLICT_TYPE_ID, &Type::Struct(id)), id);
        assert_eq!(sum_type_of(DefId(7), &Type::Struct(id)), DefId(7));
        assert_eq!(sum_type_of(CONFLICT_TYPE_ID, &Type::Struct(DefId(7))), CONFLICT_TYPE_ID);
    }
}
