//! `Type.field.check(value)` in a built program: asking a field's rule
//! before a value is stored (`docs/proposals/ask-a-rule-before-storing.md`).
//!
//! Compiled code passes the value, the plan of the field's declaring type
//! (which carries the field and its rule) and the field's name. A
//! built-in rule is asked by the one rule both engines read
//! ([`corvid_public_json::rule_breach`]); a calc rule is run through the
//! program's compiled entry ([`super::rule_entries::admits`]) under its
//! budget, as where a record is built. When the rule refuses the value,
//! the four texts of a `Refused` record are written, in the order
//! [`corvid_types::refused_fields`] gives, for compiled code to build the
//! record and answer `Err`. A rule that could not be run stops the program:
//! it is never an answer about the value, as on the interpreter.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::c_void;

use corvid_public_json::RuleSubject;
use corvid_types::Type;
use serde_json::Value as J;

use super::strings::{borrow_corvid_string, string_from_rust};
use crate::abi::CorvidString;

/// Ask the rule of the field named `field` of the plan's root type of
/// `value`. Answers 0 when the rule admits it, and 1 when it refuses it,
/// with the `Refused` record's four texts written at `refused`.
///
/// # Safety
/// `value` must be a live value of the field's type; `plan`, `plan_len`
/// and `typeinfos` as for `corvid_json_decode_typed`, for the declaring
/// type; `field` a live Corvid string; `refused` must point at room for
/// four Corvid strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_rule_check(
    value: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    field: CorvidString,
    refused: *mut CorvidString,
) -> i64 {
    // SAFETY: the caller promises `field` is a live Corvid string.
    let name = unsafe { borrow_corvid_string(&field) }.to_string();
    // SAFETY: the caller gives a plan as `corvid_json_decode_typed` takes.
    let decoded = unsafe { super::typed_json::cached_plan(plan, plan_len) };
    let types_by_id = decoded.types_by_id();
    let owner = match &decoded.root {
        Type::Struct(id) => types_by_id.get(id).copied(),
        _ => None,
    };
    let Some((owner, field)) = owner.and_then(|owner| owner.fields.iter().find(|field| field.name == name).map(|field| (owner, field))) else {
        super::native_scalar::runtime_trap(&format!("internal compiler error: a rule was asked of `{name}`, which its type does not declare"))
    };
    let Some(rule) = &field.refinement else { return 0 };
    let slot = format!("{}.{}", owner.name, field.name);
    // SAFETY: the caller promises `value` is a live value of the field's
    // type, and the plan is its declaring type's.
    let shown = |shown: bool| unsafe { super::typed_json::native_value_of_type_to_json(value, &field.ty, plan, plan_len, typeinfos, shown) };
    let found = match rule.calc() {
        Some(calc) => {
            let not_compiled = || corvid_ast::calc_rule_not_compiled(&slot, &calc.name);
            let Some(id) = calc.def_id else { super::native_scalar::runtime_trap(&not_compiled()) };
            // SAFETY: the caller promises `value` is a live value of the
            // field's type, the type the rule is written on.
            match unsafe { super::rule_entries::admits(id, &slot, &calc.name, value) } {
                None => super::native_scalar::runtime_trap(&not_compiled()),
                Some(true) => None,
                Some(false) => Some(
                    shown(true).map(|json| json.to_string()).unwrap_or_else(|reason| format!("<a value that cannot be shown: {reason}>")),
                ),
            }
        }
        None => {
            let json = shown(false).unwrap_or_else(|reason| super::native_scalar::runtime_trap(&format!("internal compiler error: a value asked of `{slot}` does not read: {reason}")));
            breach(rule, &field.ty, &json)
        }
    };
    let Some(found) = found else { return 0 };
    let spelled = rule.describe();
    let message = corvid_public_json::why_a_rule_refuses(rule, field.ty.rule_measures()).message();
    for (index, (name, _)) in corvid_types::refused_fields().into_iter().enumerate() {
        let text = match name {
            "field" => field.name.clone(),
            "rule" => spelled.clone(),
            "message" => message.clone(),
            "found" => found.clone(),
            other => unreachable!("Refused field `{other}` has no value here"),
        };
        // SAFETY: `refused_fields` gives four fields, and the caller
        // promises room for four strings at `refused`.
        unsafe { refused.add(index).write(string_from_rust(text)) };
    }
    1
}

/// The value as a refusal shows it, when the built-in `rule` on a field
/// of type `ty` refuses `json`, the value as its public JSON. A rule on an
/// optional value holds what it holds, and `null` always passes, as on the
/// interpreter. A `Decimal` is written as its text, and measured as the
/// number it is.
fn breach(rule: &corvid_ast::Refinement, ty: &Type, json: &J) -> Option<String> {
    let decimal;
    let subject = match (ty.ruled().ungrounded(), json) {
        (_, J::Null) => return None,
        (Type::Decimal, J::String(text)) => match corvid_decimal::Decimal::parse(text) {
            Ok(amount) => {
                decimal = amount;
                RuleSubject::Decimal(&decimal)
            }
            Err(_) => RuleSubject::Unmeasured,
        },
        (_, J::Number(number)) => number.as_i64().map_or(RuleSubject::Unmeasured, RuleSubject::Int),
        (_, J::String(text)) => RuleSubject::Text(text),
        (_, J::Array(items)) => RuleSubject::Items(items.len() as u64),
        _ => RuleSubject::Unmeasured,
    };
    corvid_public_json::rule_breach(rule, subject)
}
