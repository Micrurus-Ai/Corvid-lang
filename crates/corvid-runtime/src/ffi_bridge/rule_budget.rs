//! The budget a calc rule runs under in native code
//! (`docs/proposals/calc-refinements.md`, "Native code, in detail").
//!
//! A rule runs with 1,000,000 rounds and room for 16 nested calls, on the
//! interpreter and here alike. A round is one function body entered (a
//! calc, a lambda) or one pass of a loop, so both engines count the program
//! as written, whatever the compiler rewrote. A rule that loops or recurses
//! on some value ends the run with a sentence naming the field and the
//! rule. Every function a rule can reach spends a round where the
//! interpreter would, and counts each call to a calc, against the budget
//! opened here when the rule starts.
//!
//! The budget belongs to the thread that runs the rule. [`CORVID_ACTIVE_RULES`]
//! says whether any thread is in one, so compiled code outside every rule
//! tests one word and goes on.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicI64, Ordering};

use super::strings::borrow_corvid_string;
use crate::abi::CorvidString;

/// Rounds one rule may use on one value: the interpreter's own.
pub const RULE_STEPS: u64 = corvid_ast::CalcRule::ROUNDS;
/// Calls a rule may nest: the interpreter's own.
pub const RULE_CALL_DEPTH: u32 = corvid_ast::CalcRule::CALL_DEPTH;

/// How many rules are running now, on every thread. Compiled code reads it
/// before it asks for a round, so code outside every rule pays one load.
#[no_mangle]
pub static CORVID_ACTIVE_RULES: AtomicI64 = AtomicI64::new(0);

struct Running {
    /// The field and rule the outermost rule holds: a rule run inside
    /// another spends the outer one's budget and is named by it.
    slot: String,
    rule: String,
    /// Where the outermost rule's value is written, for the stop.
    place: super::stop_place::StopPlace,
    steps_left: u64,
    depth: u32,
    /// Rules begun on this thread and not yet ended.
    nested: u32,
}

thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
    /// Who answers for a rule that runs out, while the runtime checks a
    /// value it decoded from a request: that request's server answers.
    static WHEN_SPENT: Cell<Option<fn(&str) -> !>> = const { Cell::new(None) };
}

/// The rule ran out of steps or room to nest: the run stops with the
/// interpreter's sentence, naming the outermost rule, and where its value
/// is written, as the interpreter shows it. While the runtime checks a
/// request's value, the request is answered with that sentence, as
/// `corvid serve` answers it; while a program serves a request, the stop
/// is the line a server's log has always given.
fn spent(running: &Running) -> ! {
    let sentence = corvid_ast::calc_rule_did_not_finish(&running.slot, &running.rule);
    if let Some(answer) = WHEN_SPENT.with(Cell::get) {
        answer(&sentence);
    }
    if super::route_runner_exports::serving() {
        super::outage::stop_program(&format!("corvid: runtime error: {sentence}"), None)
    }
    running.place.stop(&sentence, &sentence)
}

/// Run `check` with a rule that runs out answered by `answer`, which ends
/// the run: how the runtime checks a value it decoded from a request.
pub(crate) fn answering_when_spent<R>(answer: fn(&str) -> !, check: impl FnOnce() -> R) -> R {
    let before = WHEN_SPENT.with(|slot| slot.replace(Some(answer)));
    let result = check();
    WHEN_SPENT.with(|slot| slot.set(before));
    result
}

/// A rule starts on this thread: `slot` (`Order.sku`) is held to `rule`.
/// A rule begun inside another spends the outer one's budget and runs one
/// call deeper, as the interpreter runs it; the depth is held to its limit
/// at the rule's own calls.
///
/// # Safety
/// `slot` and `rule` must be live Corvid strings; `place` is 0 or a
/// record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_rule_begin(slot: CorvidString, rule: CorvidString, place: i64) {
    // SAFETY: the caller promises `slot` and `rule` are live Corvid strings.
    let (slot, rule) = unsafe { (borrow_corvid_string(&slot).to_string(), borrow_corvid_string(&rule).to_string()) };
    // SAFETY: the caller promises `place` is 0 or a record code generation
    // wrote.
    begin_at(slot, rule, unsafe { super::stop_place::StopPlace::at(place) });
}

/// [`corvid_rule_begin`], for the runtime's own run of a rule, which has
/// no place in the program's source.
pub(crate) fn begin(slot: String, rule: String) {
    begin_at(slot, rule, super::stop_place::StopPlace::NONE);
}

fn begin_at(slot: String, rule: String, place: super::stop_place::StopPlace) {
    RUNNING.with(|running| {
        let mut running = running.borrow_mut();
        match running.as_mut() {
            Some(outer) => {
                outer.nested += 1;
                outer.depth += 1;
            }
            None => {
                *running = Some(Running { slot, rule, place, steps_left: RULE_STEPS, depth: 0, nested: 1 });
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

/// One round: a function body entered or a pass of a loop. Called only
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

/// A call to a calc starts inside a rule: one more nested call.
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

/// The rounds the rule running on this thread has left, for tests that hold
/// the count to the interpreter's.
pub fn steps_left() -> Option<u64> {
    RUNNING.with(|running| running.borrow().as_ref().map(|rule| rule.steps_left))
}
