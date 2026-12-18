//! The budget a calc rule runs under in native code
//! (`docs/proposals/calc-refinements.md`, "Native code, in detail").
//!
//! The interpreter runs a rule with 1,000,000 steps, one spent each time it
//! evaluates an expression, and room for 16 nested calls. A rule that loops
//! or recurses on some value ends the run with a sentence naming the field
//! and the rule. Compiled code counts the same: every function a rule can
//! reach spends a step where the interpreter would, and counts each call it
//! makes, against the budget opened here when the rule starts.
//!
//! The budget belongs to the thread that runs the rule. [`CORVID_ACTIVE_RULES`]
//! says whether any thread is in one, so compiled code outside every rule
//! tests one word and goes on.

use std::cell::RefCell;
use std::sync::atomic::{AtomicI64, Ordering};

use super::strings::borrow_corvid_string;
use crate::abi::CorvidString;

/// Steps one rule may use on one value: the interpreter's own.
pub const RULE_STEPS: u64 = 1_000_000;
/// Calls a rule may nest: the interpreter's own.
pub const RULE_CALL_DEPTH: u32 = 16;

/// How many rules are running now, on every thread. Compiled code reads it
/// before it asks for a step, so code outside every rule pays one load.
#[no_mangle]
pub static CORVID_ACTIVE_RULES: AtomicI64 = AtomicI64::new(0);

struct Running {
    /// The field and rule the outermost rule holds: a rule run inside
    /// another spends the outer one's budget and is named by it.
    slot: String,
    rule: String,
    steps_left: u64,
    depth: u32,
    /// Rules begun on this thread and not yet ended.
    nested: u32,
}

thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
}

/// The rule ran out of steps or room to nest: the run stops with the
/// interpreter's sentence, naming the outermost rule.
fn spent(running: &Running) -> ! {
    eprintln!(
        "corvid: runtime error: `{}`: the rule `{}` did not finish for this value: it needs more than {RULE_STEPS} steps, or nests more than {RULE_CALL_DEPTH} calls",
        running.slot, running.rule
    );
    std::process::exit(1)
}

/// A rule starts on this thread: `slot` (`Order.sku`) is held to `rule`.
/// A rule begun inside another spends the outer one's budget, and the call
/// to it counts as a nested call, as the interpreter counts it.
///
/// # Safety
/// `slot` and `rule` must be live Corvid strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_rule_begin(slot: CorvidString, rule: CorvidString) {
    let (slot, rule) = unsafe { (borrow_corvid_string(&slot).to_string(), borrow_corvid_string(&rule).to_string()) };
    RUNNING.with(|running| {
        let mut running = running.borrow_mut();
        match running.as_mut() {
            Some(outer) => {
                outer.nested += 1;
                outer.depth += 1;
                if outer.depth > RULE_CALL_DEPTH {
                    spent(outer);
                }
            }
            None => {
                *running = Some(Running { slot, rule, steps_left: RULE_STEPS, depth: 0, nested: 1 });
                CORVID_ACTIVE_RULES.fetch_add(1, Ordering::AcqRel);
            }
        }
    });
}

/// The rule begun last on this thread has its answer.
#[no_mangle]
pub extern "C" fn corvid_rule_end() {
    RUNNING.with(|running| {
        let mut slot = running.borrow_mut();
        let Some(rule) = slot.as_mut() else { return };
        rule.nested -= 1;
        if rule.nested == 0 {
            *slot = None;
            CORVID_ACTIVE_RULES.fetch_sub(1, Ordering::AcqRel);
        } else {
            rule.depth -= 1;
        }
    });
}

/// One step, where the interpreter evaluates an expression. Called only
/// while some rule runs; a thread not in a rule spends nothing.
#[no_mangle]
pub extern "C" fn corvid_rule_step() {
    RUNNING.with(|running| {
        if let Some(rule) = running.borrow_mut().as_mut() {
            if rule.steps_left == 0 {
                spent(rule);
            }
            rule.steps_left -= 1;
        }
    });
}

/// A call starts inside a rule: one more nested call.
#[no_mangle]
pub extern "C" fn corvid_rule_call_enter() {
    RUNNING.with(|running| {
        if let Some(rule) = running.borrow_mut().as_mut() {
            rule.depth += 1;
            if rule.depth > RULE_CALL_DEPTH {
                spent(rule);
            }
        }
    });
}

/// A call inside a rule returned.
#[no_mangle]
pub extern "C" fn corvid_rule_call_leave() {
    RUNNING.with(|running| {
        if let Some(rule) = running.borrow_mut().as_mut() {
            rule.depth = rule.depth.saturating_sub(1);
        }
    });
}

/// The steps the rule running on this thread has left, for tests that hold
/// the count to the interpreter's.
pub fn steps_left() -> Option<u64> {
    RUNNING.with(|running| running.borrow().as_ref().map(|rule| rule.steps_left))
}
