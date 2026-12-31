//! Forms in a built program: `form_for`, `button_for`, `address_for`
//! and the fields a page script reads, drawn by the one drawing the
//! interpreter calls (`crate::browser_forms`,
//! docs/proposals/forms-in-native-code.md).
//!
//! Native code hands each value over as its public JSON, written by the
//! encoder `to_json` uses, with the decode plan of the value's type,
//! which carries the declared types the drawing reads. Every string
//! argument is borrowed; the answer is a fresh String the caller owns.
//! A refusal, such as an empty path part in `address_for`, stops the
//! program with the interpreter's sentence, or is held inside a library
//! call, as any runtime error is.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::outage::held_or_trap;
use super::strings::string_from_rust;
use super::typed_json::{cached_plan, native_string_map_in_order};
use crate::abi::CorvidString;
use crate::browser_forms;
use corvid_public_json::plan::DecodePlan;
use corvid_resolve::DefId;
use corvid_types::Type;
use serde_json::Value as J;

fn drawn(result: Result<String, String>) -> CorvidString {
    match result {
        Ok(html) => string_from_rust(html),
        Err(sentence) => held_or_trap(&sentence),
    }
}

/// A value's public JSON, as the compiler's encoder wrote it.
///
/// # Safety
/// `text` must be a live Corvid string.
unsafe fn json(text: &CorvidString) -> J {
    // SAFETY: `text` is a live Corvid string, as this function requires.
    serde_json::from_str(unsafe { text.as_str() }).expect("the compiler's encoder writes JSON")
}

/// `text`'s characters, borrowed for as long as `text` is.
///
/// # Safety
/// `text` must be a live Corvid string.
unsafe fn text(text: &CorvidString) -> &str {
    // SAFETY: `text` is a live Corvid string, as this function requires.
    unsafe { text.as_str() }
}

/// The record a plan's root is, for a form drawn over its fields.
fn record(plan: &DecodePlan) -> Result<DefId, String> {
    match &plan.root {
        Type::Struct(id) => Ok(*id),
        Type::ImportedStruct(record) => Ok(record.def_id),
        _ => Err(browser_forms::INVALID_FORM.to_string()),
    }
}

/// The number a `form_for` call passes: the compiler's for that call,
/// which starts at 1, or 0 for none.
fn form_number(number: i64) -> Option<u32> {
    u32::try_from(number).ok().filter(|number| *number > 0)
}

/// `form_for("POST /save", initial, label)`.
///
/// # Safety
/// Each string must be a live Corvid string. `plan` must point to
/// `plan_len` bytes of a decode plan written by the compiler, which stay
/// valid for the program's lifetime.
#[no_mangle]
pub unsafe extern "C" fn corvid_form_route(target: CorvidString, label: CorvidString, value: CorvidString, plan: *const u8, plan_len: i64, number: i64) -> CorvidString {
    // SAFETY: the caller passes the compiler's plan, valid for the
    // program's lifetime, as this function's `# Safety` requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    // SAFETY: each string is a live Corvid string, as this function's
    // `# Safety` requires.
    let (target, label, value) = unsafe { (text(&target), text(&label), json(&value)) };
    drawn(record(&plan).and_then(|record| browser_forms::route_form(target, record, &value, label, form_number(number), &plan.types_by_id())))
}

/// `form_for(action, initial, label)`, posting to the action's `path`.
///
/// # Safety
/// As for [`corvid_form_route`].
#[no_mangle]
pub unsafe extern "C" fn corvid_form_action(path: CorvidString, label: CorvidString, value: CorvidString, plan: *const u8, plan_len: i64, number: i64) -> CorvidString {
    // SAFETY: the caller passes the compiler's plan, valid for the
    // program's lifetime, as this function's `# Safety` requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    // SAFETY: each string is a live Corvid string, as this function's
    // `# Safety` requires.
    let (path, label, value) = unsafe { (text(&path), text(&label), json(&value)) };
    drawn(record(&plan).and_then(|record| browser_forms::action_form(path, record, &value, label, form_number(number), &plan.types_by_id())))
}

/// `form_for(target, label)`: the blank form for the plan's root record,
/// to an action when `for_action` is not 0.
///
/// # Safety
/// As for [`corvid_form_route`].
#[no_mangle]
pub unsafe extern "C" fn corvid_form_blank(target: CorvidString, label: CorvidString, for_action: i64, plan: *const u8, plan_len: i64, number: i64) -> CorvidString {
    // SAFETY: the caller passes the compiler's plan, valid for the
    // program's lifetime, as this function's `# Safety` requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    // SAFETY: each string is a live Corvid string, as this function's
    // `# Safety` requires.
    let (target, label) = unsafe { (text(&target), text(&label)) };
    drawn(record(&plan).and_then(|record| browser_forms::blank_form(target, record, label, for_action != 0, form_number(number), &plan.types_by_id())))
}

/// `button_for(action, value, label)`: `value` travels in `field`, or
/// field by field when `field` is empty.
///
/// # Safety
/// As for [`corvid_form_route`].
#[no_mangle]
pub unsafe extern "C" fn corvid_form_button(
    path: CorvidString,
    label: CorvidString,
    field: CorvidString,
    value: CorvidString,
    plan: *const u8,
    plan_len: i64,
) -> CorvidString {
    // SAFETY: the caller passes the compiler's plan, valid for the
    // program's lifetime, as this function's `# Safety` requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    // SAFETY: each string is a live Corvid string, as this function's
    // `# Safety` requires.
    let (path, label, field, value) = unsafe { (text(&path), text(&label), text(&field), json(&value)) };
    drawn(browser_forms::action_button(path, &plan.root, &value, label, field, &plan.types_by_id()))
}

/// `address_for(target, ...)`: `count` values, each the public JSON in
/// `values[i]` of the root of the plan at `plans[i]`, `plan_lens[i]`
/// bytes long: the path's parts in order, then its query when it reads
/// one.
///
/// # Safety
/// `target` and each of the `count` strings in `values` must be live
/// Corvid strings, and `plans` and `plan_lens` must hold `count` plans as
/// [`corvid_form_route`] takes one.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_address(
    target: CorvidString,
    values: *const CorvidString,
    plans: *const *const u8,
    plan_lens: *const i64,
    count: i64,
) -> CorvidString {
    let count = usize::try_from(count).expect("the compiler passes a count of values");
    // SAFETY: `plans` and `plan_lens` each hold `count` entries, `i` is
    // below `count`, and each entry is a plan as `cached_plan` takes, as
    // this function's `# Safety` requires.
    let plans: Vec<_> = (0..count).map(|i| unsafe { cached_plan(*plans.add(i), *plan_lens.add(i)) }).collect();
    // SAFETY: `values` holds `count` live Corvid strings and `i` is below
    // `count`, as this function's `# Safety` requires.
    let given: Vec<(Type, J)> = (0..count).map(|i| (plans[i].root.clone(), unsafe { json(&*values.add(i)) })).collect();
    let types = plans.iter().flat_map(|plan| plan.types.iter()).map(|ty| (ty.id, ty)).collect();
    // SAFETY: `target` is a live Corvid string, as this function's
    // `# Safety` requires.
    drawn(browser_forms::route_address(unsafe { text(&target) }, &given, &types))
}

/// The fields a page script reads for a record: a native
/// `Map<String, List<String>>`, the root of the plan at `map_plan`, in the
/// order the interpreter answers it, by path in declared order.
///
/// # Safety
/// As for [`corvid_form_route`], and `map_plan`, `map_plan_len` and
/// `map_typeinfos` as for `corvid_json_decode_typed`.
#[no_mangle]
pub unsafe extern "C" fn corvid_browser_fields(
    value: CorvidString,
    plan: *const u8,
    plan_len: i64,
    map_plan: *const u8,
    map_plan_len: i64,
    map_typeinfos: *const *const std::ffi::c_void,
) -> i64 {
    // SAFETY: the caller passes the compiler's plan, valid for the
    // program's lifetime, as this function's `# Safety` requires.
    let plan = unsafe { cached_plan(plan, plan_len) };
    // SAFETY: each string is a live Corvid string, as this function's
    // `# Safety` requires.
    let value = unsafe { json(&value) };
    let fields = record(&plan)
        .map_err(|_| browser_forms::INVALID_BROWSER_STATE.to_string())
        .and_then(|record| browser_forms::browser_fields(record, &value, &plan.types_by_id()));
    match fields {
        Ok(fields) => {
            let entries: Vec<(String, J)> = fields.into_iter().map(|(path, row)| (path, J::from(row))).collect();
            // SAFETY: `map_plan`, `map_plan_len` and `map_typeinfos` are as
            // `corvid_json_decode_typed` takes them, as this function's
            // `# Safety` requires.
            unsafe { native_string_map_in_order(&entries, map_plan, map_plan_len, map_typeinfos) }
        }
        Err(sentence) => held_or_trap(&sentence),
    }
}
