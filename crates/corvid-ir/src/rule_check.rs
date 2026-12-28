//! Reading a lowered `Type.field.check(value)` back
//! (`docs/proposals/ask-a-rule-before-storing.md`).
//!
//! Lowering writes the call as a builtin method whose receiver is the
//! value and whose two arguments name the field: the declaring type's id
//! in the merged program, and the field's name. [`rule_check_field`] is
//! the one place those two are read, for the interpreter, the check of
//! what native code runs, and native code itself.

use crate::types::{IrExpr, IrExprKind, IrLiteral, IrType};
use corvid_resolve::DefId;
use corvid_types::BuiltinMethodKind;

/// The field a lowered `Type.field.check(value)` asks: the declaring
/// type's id and the field's name. `None` for any other call.
pub fn rule_check_field(kind: BuiltinMethodKind, args: &[IrExpr]) -> Option<(DefId, &str)> {
    if kind != BuiltinMethodKind::RuleCheck {
        return None;
    }
    match (&args.first()?.kind, &args.get(1)?.kind) {
        (IrExprKind::Literal(IrLiteral::Int(owner)), IrExprKind::Literal(IrLiteral::String(field))) => {
            Some((DefId(u32::try_from(*owner).ok()?), field.as_str()))
        }
        _ => None,
    }
}

/// The field a lowered rule check asks, as the source names it
/// (`Person.name`), among the program's `types`. `None` for any other
/// call, or a type the program does not hold.
pub fn rule_check_slot(types: &[IrType], kind: BuiltinMethodKind, args: &[IrExpr]) -> Option<String> {
    let (owner, field) = rule_check_field(kind, args)?;
    let owner = types.iter().find(|declared| declared.id == owner)?;
    Some(format!("{}.{field}", owner.name))
}

/// Whether `check` can ask the rule of the field `owner.field`, among the
/// program's `types`: a field of a record or a table that has a rule. A
/// server's log names the `check` that would have answered the caller
/// when a value it did not ask about breaks such a rule, and only then;
/// `corvid serve` and a built server both ask this.
pub fn rule_can_be_asked<'a>(types: impl IntoIterator<Item = &'a IrType>, owner: &str, field: &str) -> bool {
    types.into_iter().any(|declared| {
        declared.name == owner && declared.variants.is_empty() && declared.fields.iter().any(|declared| declared.name == field && declared.refinement.is_some())
    })
}
