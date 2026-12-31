//! The native backend holds a `Ranked<Row>` as an ordinary record.
//!
//! A `nearest` search answers each row with its score as a `Ranked<Row>`:
//! `item` and `score`. The interpreter holds every search result under one
//! reserved type, `RANKED_TYPE_ID`, whatever the row. A native record's
//! field has one fixed type, so each distinct row type gets its own record:
//! the public JSON mapping's own declaration
//! (`corvid_public_json::ranked_decl`), under an id from
//! `corvid_types::RANKED_RECORD_IDS`. Rewriting the type once, before
//! ownership analysis, lets every native mechanism for a declared record
//! apply unchanged: reading `r.item` and `r.score`, reference counting, and
//! the decode plan the runtime builds a search's answer from.

use corvid_ir::{IrFile, IrType};
use corvid_resolve::DefId;
use corvid_types::{Type, RANKED_RECORD_IDS};

/// Rewrite every `Ranked<Row>` in `ir` as its record, and declare one per
/// distinct row type.
pub(crate) fn represent_ranked_as_records(ir: &mut IrFile, written: &mut crate::written_types::WrittenTypes) {
    let mut rows: Vec<Type> = Vec::new();
    corvid_ir::for_each_compiled_type_mut(ir, &mut |slot| {
        slot.replace_within(&mut |ty| {
            let Type::Ranked(row) = ty else { return false };
            let index = rows.iter().position(|seen| seen == row.as_ref()).unwrap_or_else(|| {
                rows.push(row.as_ref().clone());
                rows.len() - 1
            });
            *ty = Type::Struct(record_id(index));
            true
        });
    });
    for (index, row) in rows.into_iter().enumerate() {
        written.record(record_id(index), Type::Ranked(Box::new(row.clone())));
        ir.types.push(ranked_record(record_id(index), &row));
    }
}

fn record_id(index: usize) -> DefId {
    let id = RANKED_RECORD_IDS.start + u32::try_from(index).expect("fewer row types than the band holds");
    assert!(RANKED_RECORD_IDS.contains(&id), "more distinct Ranked row types than the reserved band holds");
    DefId(id)
}

fn ranked_record(id: DefId, row: &Type) -> IrType {
    IrType { id, ..corvid_public_json::ranked_decl(row) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_row_type_gets_one_record_with_the_interpreter_s_fields() {
        let record = ranked_record(record_id(0), &Type::String);
        let fields: Vec<(&str, &Type)> = record.fields.iter().map(|f| (f.name.as_str(), &f.ty)).collect();
        assert_eq!(fields, [("item", &Type::String), ("score", &Type::Float)]);
        assert_eq!(record.name, "Ranked");
        assert!(RANKED_RECORD_IDS.contains(&record.id.0));
    }
}
