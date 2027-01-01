//! The risk an action's `@approval` declares, for as long as that action's
//! agent runs in native code, so an `approve` anywhere inside it shows the
//! action's risk on its approval card, as on the interpreter
//! (`crate::approvals::with_declared_risk`, which the interpreter scopes
//! around the action's body).
//!
//! A compiled action whose `@approval` declares a risk calls
//! [`corvid_declared_risk_enter`] when it begins and
//! [`corvid_declared_risk_leave`] on every way out, beside its agent frame's
//! own enter and leave. The innermost risk is the one shown. A parallel arm
//! runs with its own copy of the risks of the code that started it, put in
//! place by the arm scheduler whenever the arm runs, so an arm never reads a
//! sibling's.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::cell::RefCell;

thread_local! {
    /// The risks of the actions running now on this thread, innermost last.
    static RISKS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The risk declared by the innermost action running now, if any.
pub(crate) fn current() -> Option<String> {
    RISKS.with(|risks| risks.borrow().last().cloned())
}

/// The risks of the code running now, for an arm it starts.
pub(crate) fn inherited() -> Vec<String> {
    RISKS.with(|risks| risks.borrow().clone())
}

/// Puts `risks` in place of the running code's own, and returns those.
pub(crate) fn swap(risks: Vec<String>) -> Vec<String> {
    RISKS.with(|held| std::mem::replace(&mut *held.borrow_mut(), risks))
}

/// An action declaring `risk` begins.
///
/// # Safety
/// `risk` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_declared_risk_enter(risk: crate::abi::CorvidString) {
    // SAFETY: the caller promises `risk` is a live Corvid string.
    let risk = unsafe { risk.as_str() }.to_string();
    RISKS.with(|risks| risks.borrow_mut().push(risk));
}

/// The action that began last ends.
#[no_mangle]
pub extern "C" fn corvid_declared_risk_leave() {
    RISKS.with(|risks| {
        risks.borrow_mut().pop();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The innermost action's risk is shown, and leaving it shows the one
    /// around it again; an arm's copy is its own.
    #[test]
    fn the_innermost_actions_risk_is_the_one_shown() {
        assert_eq!(current(), None);
        RISKS.with(|risks| risks.borrow_mut().push("ticket change".into()));
        RISKS.with(|risks| risks.borrow_mut().push("refund".into()));
        assert_eq!(current().as_deref(), Some("refund"));
        let arm = inherited();
        corvid_declared_risk_leave();
        assert_eq!(current().as_deref(), Some("ticket change"));
        let outer = swap(arm);
        assert_eq!(current().as_deref(), Some("refund"), "the arm runs with the risks it was started with");
        swap(outer);
        corvid_declared_risk_leave();
        assert_eq!(current(), None);
    }
}
