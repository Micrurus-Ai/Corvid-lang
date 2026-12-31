//! A value a calc rule refuses, in native code
//! (`docs/proposals/calc-refinements.md`, "Native code, in detail").
//!
//! Where a record or variant is built, or a field assigned, compiled code
//! runs the field's rule on the value. When the rule answers `false` it
//! calls [`corvid_rule_refused`] with the sentence around the value, which
//! the compiler takes from the one place the interpreter takes it
//! ([`corvid_ast::CalcRule::refusal`]), and the value's own type plan. The
//! value is shown as its public JSON, as the interpreter shows it, with
//! every `Secret` in it written as `<redacted>`.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::c_void;

use super::strings::borrow_corvid_string;
use crate::abi::CorvidString;

/// Stop with `before`, the value as public JSON, and `after`. In a library
/// call whose code tests the slot right after, the failure is held for the
/// host instead, as a range refinement's is.
///
/// # Safety
/// `value` must be a live value of the plan's root type; `plan`,
/// `plan_len` and `typeinfos` as for `corvid_json_decode_typed`; `before`
/// and `after` live Corvid strings; `place` 0 or a record code
/// generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_rule_refused(
    value: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    before: CorvidString,
    after: CorvidString,
    place: i64,
) {
    // SAFETY: the caller promises `value` is a live value of the plan's
    // root type, and a plan as `corvid_json_decode_typed` takes.
    let shown = unsafe { super::typed_json::native_value_to_shown_json(value, plan, plan_len, typeinfos) }
        .unwrap_or_else(|error| super::native_scalar::runtime_trap(&format!("internal compiler error: a refused value does not read: {error}")))
        .to_string();
    // SAFETY: the caller promises `before` and `after` are live Corvid
    // strings.
    let sentence = unsafe { format!("{}{shown}{}", borrow_corvid_string(&before), borrow_corvid_string(&after)) };
    if !super::outage::hold_runtime_error(&sentence) {
        // SAFETY: the caller promises `place` is 0 or a record code
        // generation wrote.
        super::rule_to_ask::stop_on_breach(&sentence, unsafe { super::stop_place::StopPlace::at(place) });
    }
}
