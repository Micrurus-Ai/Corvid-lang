//! A value a built server decodes from a request, held to every calc rule
//! inside it (`docs/proposals/calc-refinements.md`, "Native code, in
//! detail", step b).
//!
//! The decoder cannot run a calc, so the route runner decodes with the
//! rules left to it (`corvid_public_json::leaving_calc_rules_to_the_caller`)
//! and then runs each rule here, through the program's compiled entries
//! (`rule_entries`), under the budget a rule always runs under. What a rule
//! refuses is answered from `corvid_public_json::calc_rule_answers`, as
//! `corvid serve` answers it.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::c_void;

use corvid_public_json::calc_rule_answers::{rules_not_checked, rules_refused_input, AlsoRefused, RefusedByRule, RULE_NOT_CHECKED};
use corvid_public_json::refused_input::{error_code, RefusedInput, Sent, WhichRules};
use corvid_public_json::{PassedOver, MOST_REFUSED};

use super::route_runner_exports::{answer_envelope, answer_refused, answer_refused_input};

/// Add each value inside `value` that a calc rule refuses to `refused`, at
/// its place under `root`, outermost first, until `refused` holds
/// `MOST_REFUSED`: past that no rule runs, so a hostile value cannot make
/// the server run rules without end. `Err` is a rule that could not be run,
/// with the sentence that says so.
///
/// # Safety
/// `value` must be a live value of the plan's root type; `plan`,
/// `plan_len` and `typeinfos` as for `corvid_json_decode_typed`.
pub(super) unsafe fn refused_within(
    value: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    root: &str,
    refused: &mut Vec<RefusedByRule>,
) -> Result<(), String> {
    if refused.len() >= MOST_REFUSED {
        return Ok(());
    }
    // SAFETY: the caller promises `value` is a live value of the plan's
    // root type, and the plan is one `corvid_json_decode_typed` takes;
    // each field handed to the closure is a live value of its field's type,
    // the type its rule is written on.
    unsafe {
        super::typed_json::each_calc_field(value, plan, plan_len, typeinfos, root, &mut |field, shown| {
            let slot = format!("{}.{}", field.owner, field.field.name);
            let rule = field.rule;
            let not_compiled = || corvid_ast::calc_rule_not_compiled(&slot, &rule.name);
            let calc = rule.def_id.ok_or_else(not_compiled)?;
            match super::rule_entries::admits(calc, &slot, &rule.name, field.bits) {
                None => Err(not_compiled()),
                Some(true) => Ok(true),
                Some(false) => {
                    refused.push(RefusedByRule {
                        path: field.path.to_string(),
                        slot: slot.clone(),
                        rule: rule.name.clone(),
                        message: rule.message.clone(),
                        found: shown(),
                        label: Some(field.field.shown_label()),
                    });
                    Ok(refused.len() < MOST_REFUSED)
                }
            }
        })
    }
}

/// The values one failed decode passed over, with the plan it read them
/// through, whose types they are read again with.
pub(super) struct PassedOverIn {
    pub(super) values: Vec<PassedOver>,
    plan: usize,
    plan_len: i64,
    typeinfos: usize,
}

impl PassedOverIn {
    pub(super) fn new(values: Vec<PassedOver>, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> Self {
        Self { values, plan: plan as usize, plan_len, typeinfos: typeinfos as usize }
    }
}

/// Answer `refused`, the `400` for request values that did not decode, as
/// they were `sent`, with each value a calc rule refuses among those the
/// decode passed over added to its list, where the order what was sent is
/// read puts it,
/// as `corvid serve` answers (`corvid_public_json::calc_rule_answers::AlsoRefused`).
/// A rule that could not be run is answered by `not_checked`.
///
/// # Safety
/// Each [`PassedOverIn`]'s plan is live, as for `corvid_json_decode_typed`.
pub(super) unsafe fn answer_refused_with_rules(mut refused: RefusedInput, sent: Sent, passed: &[PassedOverIn], not_checked: fn(&str) -> !) -> ! {
    // SAFETY: the caller promises each group's plan is live.
    let also = super::rule_budget::answering_when_spent(not_checked, || unsafe { refused_among(passed) });
    match also {
        Ok(also) => also.add_to_input(sent, &mut refused),
        Err(sentence) => not_checked(&sentence),
    }
    answer_refused_input(&refused)
}

/// Run the rule of each value a failed decode passed over, on the value
/// alone, as the interpreter does (`corvid_vm`'s `hold_passed_over`): what
/// it holds was passed over and is listed in its own right.
///
/// # Safety
/// Each [`PassedOverIn`]'s plan is live, as for `corvid_json_decode_typed`.
unsafe fn refused_among(passed: &[PassedOverIn]) -> Result<AlsoRefused, String> {
    let mut also = AlsoRefused::default();
    for group in passed {
        for one in &group.values {
            let Some(rule) = one.field.refinement.as_ref().and_then(corvid_ast::Refinement::calc) else { continue };
            let slot = format!("{}.{}", one.owner, one.field.name);
            let not_compiled = || corvid_ast::calc_rule_not_compiled(&slot, &rule.name);
            let calc = rule.def_id.ok_or_else(not_compiled)?;
            // The decoder read this JSON as the field's type a moment ago,
            // so it reads again; if it does not, the rule cannot be run.
            // SAFETY: the caller promises the group's plan is live; `raw`
            // is JSON, read again as the field's type.
            let (bits, found) = unsafe { super::typed_json::passed_over_value(&one.raw, &one.field.ty, group.plan as *const u8, group.plan_len, group.typeinfos as *const *const c_void) }
                .map_err(|why| format!("the rules of a decoded value could not be checked: `{}` did not read again as its type: {why}", one.path))?;
            // SAFETY: `bits` was just read as the field's type, the type its
            // rule is written on.
            match unsafe { super::rule_entries::admits(calc, &slot, &rule.name, bits) } {
                None => return Err(not_compiled()),
                Some(true) => {}
                Some(false) => {
                    let refused = RefusedByRule { path: one.path.clone(), slot: slot.clone(), rule: rule.name.clone(), message: rule.message.clone(), found, label: Some(one.field.shown_label()) };
                    also.push(one.refused_before, refused);
                }
            }
        }
    }
    Ok(also)
}

/// Hold a route's decoded `query`, form or `body`, as it was `sent`, to its
/// rules, answering as `corvid serve` does when one refuses: `400` under
/// the code that part of a request has ([`error_code`]) naming
/// every refused value, or `500` `rule_not_checked` when a rule could not
/// be run, which is the server's failure and not the caller's.
///
/// # Safety
/// As for [`refused_within`].
pub(super) unsafe fn hold_route_value(value: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void, sent: Sent) {
    let mut refused = Vec::new();
    // SAFETY: as this function's caller promises.
    let checked = super::rule_budget::answering_when_spent(route_rule_not_checked, || unsafe {
        refused_within(value, plan, plan_len, typeinfos, "", &mut refused)
    });
    if let Err(sentence) = checked {
        route_rule_not_checked(&sentence);
    }
    if let Some(input) = rules_refused_input(error_code(sent, WhichRules::OnlyOwn), sent, &refused) {
        answer_refused_input(&input);
    }
}

pub(super) fn route_rule_not_checked(sentence: &str) -> ! {
    answer_envelope(500, rules_not_checked(RULE_NOT_CHECKED, sentence))
}

/// One decoded input of an action, held until every input is decoded:
/// a refused decode is answered before any rule runs, as `corvid serve`
/// answers it.
struct HeldInput {
    value: i64,
    plan: usize,
    plan_len: i64,
    typeinfos: usize,
    place: String,
}

static HELD: std::sync::Mutex<Vec<HeldInput>> = std::sync::Mutex::new(Vec::new());

/// Keep an action's decoded input, at `place` in what was sent (its
/// parameter's name, or nothing for one record that is the whole input),
/// for [`hold_action_inputs`].
///
/// # Safety
/// As for [`refused_within`], and `value` stays live until the call's
/// inputs are held to their rules.
pub(super) unsafe fn keep_action_input(value: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void, place: &str) {
    HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(HeldInput {
        value,
        plan: plan as usize,
        plan_len,
        typeinfos: typeinfos as usize,
        place: place.to_string(),
    });
}

/// Hold every input of an action's call to its rules, once all are
/// decoded, answering as `corvid serve` answers an action's input sent as
/// `sent`: `400` under its code ([`error_code`]), naming every refused
/// value, or the sentence of a rule that could not be run.
pub(super) fn hold_action_inputs(sent: Sent) {
    let held = std::mem::take(&mut *HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
    let not_checked = rule_not_checked_for(sent);
    let mut refused = Vec::new();
    for input in &held {
        // SAFETY: `keep_action_input`'s caller promised the plan and a
        // value that stays live until the call's inputs are held, which is
        // now.
        let checked = super::rule_budget::answering_when_spent(not_checked, || unsafe {
            refused_within(input.value, input.plan as *const u8, input.plan_len, input.typeinfos as *const *const c_void, &input.place, &mut refused)
        });
        if let Err(sentence) = checked {
            not_checked(&sentence);
        }
    }
    if let Some(input) = rules_refused_input(error_code(sent, WhichRules::OnlyOwn), sent, &refused) {
        answer_refused_input(&input);
    }
}

/// How a rule that could not be run is answered for an action's input
/// sent as `sent`.
pub(super) fn rule_not_checked_for(sent: Sent) -> fn(&str) -> ! {
    if sent == Sent::ActionForm {
        form_rule_not_checked
    } else {
        input_rule_not_checked
    }
}

pub(super) fn input_rule_not_checked(sentence: &str) -> ! {
    answer_refused(&rules_not_checked("invalid_input", sentence))
}

pub(super) fn form_rule_not_checked(sentence: &str) -> ! {
    answer_refused(&rules_not_checked("invalid_form", sentence))
}
