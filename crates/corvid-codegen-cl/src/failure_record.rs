//! The native backend holds a caught `Failure` as an ordinary record, and
//! its `FailureKind` as an ordinary sum type (failure values FV-2).
//!
//! The interpreter holds a `Failure` as a record of the fields
//! `corvid_types::failure_fields` declares, in that order, under the
//! reserved `FAILURE_TYPE_ID`, and its kind as a unit variant of the
//! reserved `FAILURE_KIND_TYPE_ID`, one variant per
//! `corvid_ast::FailureKind`, in that order. Rewriting both types once,
//! before ownership analysis, as `JsonError` and `RegexMatch` are, lets
//! every native mechanism apply unchanged: field reads, `match` on the
//! kind, reference counting, and the decode plan the runtime builds the
//! record from (`corvid_outage_failure`).

use corvid_ast::Span;
use corvid_ir::{IrEnumVariant, IrField, IrFile, IrType};
use corvid_types::{Type, FAILURE_KIND_TYPE_ID, FAILURE_TYPE_ID};

/// Rewrite every `Failure` and `FailureKind` in `ir` as their native
/// declarations, and declare both when the program mentions either.
pub(crate) fn represent_failure_as_record(ir: &mut IrFile) {
    let mut mentioned = false;
    corvid_ir::for_each_compiled_type_mut(ir, &mut |slot| mentioned |= slot.replace_within(&mut native));
    if mentioned {
        for declared in [failure_record(), failure_kind_enum()] {
            if !ir.types.iter().any(|ty| ty.id == declared.id) {
                ir.types.push(declared);
            }
        }
    }
}

/// The native type for a checker type that is a failure or its kind.
fn native(ty: &mut Type) -> bool {
    match ty {
        Type::Failure => *ty = Type::Struct(FAILURE_TYPE_ID),
        Type::FailureKind => *ty = Type::Struct(FAILURE_KIND_TYPE_ID),
        _ => return false,
    }
    true
}

/// The record declaration native code uses for `Failure`, its `kind` field
/// already the native `FailureKind`.
pub fn failure_record() -> IrType {
    let span = Span::new(0, 0);
    IrType {
        id: FAILURE_TYPE_ID,
        name: "Failure".into(),
        fields: corvid_types::failure_fields()
            .into_iter()
            .map(|(name, mut ty)| {
                native(&mut ty);
                IrField { name: name.into(), ty, refinement: None, json_key: None, span }
            })
            .collect(),
        variants: Vec::new(),
        span,
    }
}

/// The sum type native code uses for `FailureKind`: one unit variant per
/// kind, each kind's index its variant index.
pub fn failure_kind_enum() -> IrType {
    let span = Span::new(0, 0);
    IrType {
        id: FAILURE_KIND_TYPE_ID,
        name: "FailureKind".into(),
        fields: Vec::new(),
        variants: corvid_ast::FailureKind::ALL
            .into_iter()
            .map(|kind| IrEnumVariant { name: kind.name().into(), fields: Vec::new(), span })
            .collect(),
        span,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_has_the_interpreter_s_fields_in_order() {
        let names: Vec<String> = failure_record().fields.iter().map(|f| f.name.clone()).collect();
        let expected: Vec<String> = corvid_types::failure_fields().iter().map(|(name, _)| name.to_string()).collect();
        assert_eq!(names, expected);
        assert_eq!(failure_record().fields[0].ty, Type::Struct(FAILURE_KIND_TYPE_ID));
    }

    #[test]
    fn each_kind_is_the_variant_at_its_index() {
        for (index, variant) in failure_kind_enum().variants.iter().enumerate() {
            assert_eq!(variant.name, corvid_ast::FailureKind::ALL[index].name());
        }
    }
}
