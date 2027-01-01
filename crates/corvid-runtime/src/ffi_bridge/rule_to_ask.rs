//! The line a built server's log gives when a value the program did not
//! ask about breaks a field's rule: the run stops, the caller is answered
//! `500`, and the log names the `check` that would have answered the
//! caller instead (`docs/proposals/ask-a-rule-before-storing.md`), as
//! `corvid serve`'s log does.
//!
//! Compiled code names the field ([`corvid_rule_breached_at`]) just before
//! it stops on a breach of the rule of a record's or a table's field, the
//! fields `corvid_ir::rule_can_be_asked` says `check` can ask. The stop's
//! own sentence is unchanged; the hint is added only while the program
//! serves a request, so a program run from the command line stops with the
//! interpreter's words.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::sync::Mutex;

use super::strings::borrow_corvid_string;
use crate::abi::CorvidString;

/// The field whose rule the value about to stop the run breaks, when
/// compiled code named one.
static BREACHED: Mutex<Option<String>> = Mutex::new(None);

/// Name the field, `Type.field`, whose rule a value breaks, before the run
/// stops on it.
///
/// # Safety
/// `slot` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_rule_breached_at(slot: CorvidString) {
    // SAFETY: the caller promises `slot` is a live Corvid string.
    let slot = unsafe { borrow_corvid_string(&slot) }.to_string();
    *BREACHED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(slot);
}

/// Stop the run on `sentence`, a value that breaks a field's rule, at
/// `place`. While the program serves a request it stops with the line a
/// server's log has always given: the sentence as a run-time error and,
/// when compiled code named the field, the `check` to ask first. From the
/// command line it stops with the interpreter's lines, `error:`, the
/// sentence and where the value is written, or with the sentence alone
/// when the program was compiled without its sources.
pub(super) fn stop_on_breach(sentence: &str, place: super::stop_place::StopPlace) -> ! {
    let breached = BREACHED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
    if !super::route_runner_exports::serving() {
        place.stop(sentence, sentence)
    }
    match breached {
        // The log's hint is the server's, not the run's words.
        Some(slot) => super::outage::stop_program_saying(&format!("corvid: runtime error: {sentence}; {}", corvid_ast::ask_the_rule_first(&slot)), sentence, None),
        None => super::outage::stop_program(&format!("corvid: runtime error: {sentence}"), None),
    }
}
