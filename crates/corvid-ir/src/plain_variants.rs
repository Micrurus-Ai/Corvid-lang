//! Which declared types are written as a variant's name in request text:
//! a sum type whose variants all have no fields. `corvid serve` and a
//! built server's route runner ask this one rule about the same IR.

use std::collections::HashMap;

use corvid_resolve::DefId;
use corvid_types::Type;

use crate::types::IrType;

/// Whether `ty` is a sum type whose variants all have no fields, as the IR
/// declares it: the server's answer to the question the checker answers
/// from the source.
pub fn has_plain_variants(ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> bool {
    crate::declared_type(ty, types_by_id)
        .is_some_and(|t| !t.variants.is_empty() && t.variants.iter().all(|v| v.fields.is_empty()))
}
