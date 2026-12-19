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

use std::ffi::c_void;

use corvid_public_json::calc_rule_answers::{rules_not_checked, rules_refused, RefusedByRule, RULE_NOT_CHECKED};
use corvid_public_json::MOST_REFUSED;

use super::route_runner_exports::{answer_envelope, answer_refused};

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
                    });
                    Ok(refused.len() < MOST_REFUSED)
                }
            }
        })
    }
}

/// Hold a route's decoded `query`, form or `body` to its rules, answering
/// as `corvid serve` does when one refuses: `400` under `error` naming
/// every refused value, or `500` `rule_not_checked` when a rule could not
/// be run, which is the server's failure and not the caller's.
///
/// # Safety
/// As for [`refused_within`].
pub(super) unsafe fn hold_route_value(value: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void, error: &str) {
    let mut refused = Vec::new();
    let checked = super::rule_budget::answering_when_spent(route_rule_not_checked, || unsafe {
        refused_within(value, plan, plan_len, typeinfos, "", &mut refused)
    });
    if let Err(sentence) = checked {
        route_rule_not_checked(&sentence);
    }
    if let Some(body) = rules_refused(error, &refused) {
        answer_refused(&body);
    }
}

fn route_rule_not_checked(sentence: &str) -> ! {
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
/// decoded, answering as `corvid serve` answers an action's input: `400`
/// under `error` (`invalid_input` for JSON, `invalid_form` for a form),
/// naming every refused value, or the sentence of a rule that could not
/// be run.
pub(super) fn hold_action_inputs(form: bool) {
    let held = std::mem::take(&mut *HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
    let (error, not_checked): (&str, fn(&str) -> !) =
        if form { ("invalid_form", form_rule_not_checked) } else { ("invalid_input", input_rule_not_checked) };
    let mut refused = Vec::new();
    for input in &held {
        let checked = super::rule_budget::answering_when_spent(not_checked, || unsafe {
            refused_within(input.value, input.plan as *const u8, input.plan_len, input.typeinfos as *const *const c_void, &input.place, &mut refused)
        });
        if let Err(sentence) = checked {
            not_checked(&sentence);
        }
    }
    if let Some(body) = rules_refused(error, &refused) {
        answer_refused(&body);
    }
}

fn input_rule_not_checked(sentence: &str) -> ! {
    answer_refused(&rules_not_checked("invalid_input", sentence))
}

fn form_rule_not_checked(sentence: &str) -> ! {
    answer_refused(&rules_not_checked("invalid_form", sentence))
}
