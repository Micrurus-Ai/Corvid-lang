//! Who checks a calc rule when a value is decoded (calc refinements).
//!
//! A field refined by a calc (`sku: String where valid_sku`) needs the
//! calc run on its value. A decoder has nothing that can run one, so by
//! default it refuses every value of such a field, by name: nothing is
//! decoded unchecked.
//!
//! A caller that will run the rules itself, on the decoded value, says
//! so by decoding inside [`leaving_calc_rules_to_the_caller`]. Only then
//! does a decoder pass a calc-refined field through. The interpreter's
//! `decode_holding_rules` is the one caller, and it runs the rules before
//! it returns the value, so the two cannot be separated.

use std::cell::Cell;

thread_local! {
    static CALLER_CHECKS: Cell<bool> = const { Cell::new(false) };
}

/// Decode with `decode`, leaving calc rules to the caller, who must run
/// them on the result before using it. A decode is one call on one
/// thread, so the promise is scoped to exactly this call, and is withdrawn
/// when it returns or unwinds.
pub fn leaving_calc_rules_to_the_caller<R>(decode: impl FnOnce() -> R) -> R {
    struct Withdraw(bool);
    impl Drop for Withdraw {
        fn drop(&mut self) {
            CALLER_CHECKS.with(|checks| checks.set(self.0));
        }
    }
    let _withdraw = Withdraw(CALLER_CHECKS.with(|checks| checks.replace(true)));
    decode()
}

/// Whether the caller of the decode in progress has promised to run calc
/// rules on its result. `false` unless inside
/// [`leaving_calc_rules_to_the_caller`].
pub fn caller_checks_calc_rules() -> bool {
    CALLER_CHECKS.with(Cell::get)
}

/// What a decoder expects of a value at a calc-refined field it cannot
/// check: the value the rule accepts, said to be unchecked. Every engine's
/// decoder refuses with it, so a refusal reads alike wherever it ran.
pub fn calc_rule_expected(rule: &str) -> String {
    format!("a value the calc `{rule}` accepts, which decoding cannot check yet")
}

/// A value held at a calc-refined field where the rule cannot be run, as
/// a refusal shows it: `shown`, the value, and that the rule has not
/// checked it. A stored row read back shows its field this way on both
/// engines.
pub fn calc_rule_unchecked(shown: &str, rule: &str) -> String {
    format!("{shown}, which the calc `{rule}` has not checked here")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_promise_holds_for_one_call_and_is_withdrawn_even_on_a_panic() {
        assert!(!caller_checks_calc_rules());
        assert!(leaving_calc_rules_to_the_caller(caller_checks_calc_rules));
        assert!(!caller_checks_calc_rules());
        // Nested calls keep it; leaving the inner one does not end the outer.
        leaving_calc_rules_to_the_caller(|| {
            leaving_calc_rules_to_the_caller(|| ());
            assert!(caller_checks_calc_rules());
        });
        let unwound = std::panic::catch_unwind(|| leaving_calc_rules_to_the_caller(|| panic!("decode failed")));
        assert!(unwound.is_err() && !caller_checks_calc_rules());
        // Another thread makes no promise.
        leaving_calc_rules_to_the_caller(|| assert!(!std::thread::spawn(caller_checks_calc_rules).join().unwrap()));
    }
}
