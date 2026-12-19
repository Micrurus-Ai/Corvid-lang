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
//!
//! A decode that fails gives the caller no value to run the rules on,
//! though other values in what was sent did decode. So each value passed
//! over is also listed ([`PassedOver`]), and the caller runs the rules of
//! the listed values when the decode fails: every refused value is then
//! reported in one answer, whichever kind of rule refused it.

use corvid_ir::IrField;
use std::cell::{Cell, RefCell};

thread_local! {
    static CALLER_CHECKS: Cell<bool> = const { Cell::new(false) };
    /// The values passed over by the decode in progress, in the order read.
    static PASSED_OVER: RefCell<Vec<PassedOver>> = const { RefCell::new(Vec::new()) };
    /// How many values the decode in progress has refused so far.
    static REFUSED_SO_FAR: Cell<usize> = const { Cell::new(0) };
}

/// A value of a field refined by a calc that a decoder passed over,
/// leaving its rule to the caller.
#[derive(Debug, Clone)]
pub struct PassedOver {
    /// Where the value sits in what was sent, as the decoder names it.
    pub path: String,
    /// The record or variant that declares the field.
    pub owner: String,
    /// The field, with its type and its rule.
    pub field: IrField,
    /// The value, in the public JSON form of the field's type.
    pub raw: serde_json::Value,
    /// How many values the decode had refused when it read this one: its
    /// place among them, in the order the decode reads.
    pub refused_before: usize,
}

/// Decode with `decode`, leaving calc rules to the caller, who must run
/// them on the result before using it. A decode is one call on one
/// thread, so the promise is scoped to exactly this call, and is withdrawn
/// when it returns or unwinds.
pub fn leaving_calc_rules_to_the_caller<R>(decode: impl FnOnce() -> R) -> R {
    leaving_calc_rules_and_listing_them(decode).0
}

/// [`leaving_calc_rules_to_the_caller`], also giving every value the
/// decode passed over, in the order read: what the caller runs the rules
/// on when the decode failed and there is no decoded value to walk. At
/// most [`crate::MOST_REFUSED`] are listed, so a decode keeps a bounded
/// copy of what was sent.
pub fn leaving_calc_rules_and_listing_them<R>(decode: impl FnOnce() -> R) -> (R, Vec<PassedOver>) {
    struct Withdraw(bool, Vec<PassedOver>, usize);
    impl Drop for Withdraw {
        fn drop(&mut self) {
            CALLER_CHECKS.with(|checks| checks.set(self.0));
            PASSED_OVER.with(|passed| *passed.borrow_mut() = std::mem::take(&mut self.1));
            REFUSED_SO_FAR.with(|count| count.set(self.2));
        }
    }
    // An enclosing decode's list and count are kept, and put back.
    let _withdraw = Withdraw(
        CALLER_CHECKS.with(|checks| checks.replace(true)),
        PASSED_OVER.with(|passed| std::mem::take(&mut *passed.borrow_mut())),
        REFUSED_SO_FAR.with(|count| count.replace(0)),
    );
    let decoded = decode();
    let passed = PASSED_OVER.with(|passed| std::mem::take(&mut *passed.borrow_mut()));
    (decoded, passed)
}

/// List a value a decoder passed over, for the caller who promised to run
/// its rule.
pub(crate) fn pass_over(owner: &str, path: &str, field: &IrField, raw: &serde_json::Value) {
    PASSED_OVER.with(|passed| {
        let mut passed = passed.borrow_mut();
        if passed.len() < crate::MOST_REFUSED {
            passed.push(PassedOver {
                path: path.to_string(),
                owner: owner.to_string(),
                field: field.clone(),
                raw: raw.clone(),
                refused_before: refused_so_far(),
            });
        }
    });
}

/// How many values the decode in progress has refused so far.
pub fn refused_so_far() -> usize {
    REFUSED_SO_FAR.with(Cell::get)
}

/// Say how many values the decode in progress has refused so far. Each
/// reader that gathers refusals says so as it gathers them, which is what
/// places a value passed over among them. Outside
/// [`leaving_calc_rules_to_the_caller`] nothing is passed over, and
/// nothing is noted.
pub fn note_refused_so_far(count: usize) {
    if caller_checks_calc_rules() {
        REFUSED_SO_FAR.with(|so_far| so_far.set(count));
    }
}

/// Decode with `decode` a value that sits at `place` in what was sent, such
/// as one parameter of several: every value it passes over is listed under
/// `place`, as its refusals are ([`crate::path_under`]).
pub fn passing_over_under<R>(place: &str, decode: impl FnOnce() -> R) -> R {
    let mark = PASSED_OVER.with(|passed| passed.borrow().len());
    let decoded = decode();
    PASSED_OVER.with(|passed| {
        for one in passed.borrow_mut().iter_mut().skip(mark) {
            one.path = crate::path_under(place, &one.path);
        }
    });
    decoded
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

    fn ruled_field() -> IrField {
        let rule = corvid_ast::CalcRule { name: "valid_sku".into(), span: corvid_ast::Span::new(0, 0), message: None, def_id: Some(1), refuses_empty_text: false };
        IrField {
            name: "sku".into(),
            ty: corvid_types::Type::String,
            refinement: Some(corvid_ast::Refinement::Calc(rule)),
            json_key: None,
            label: None,
            span: corvid_ast::Span::new(0, 0),
        }
    }

    #[test]
    fn a_value_passed_over_is_listed_for_the_one_decode_it_belongs_to() {
        let field = ruled_field();
        let sent = serde_json::json!("SKU-1");
        // With no promise the value is refused, and nothing is listed.
        assert!(crate::refinement_violation_in("Line", "sku", &field, &sent).is_some());
        let ((), listed) = leaving_calc_rules_and_listing_them(|| {
            assert!(crate::refinement_violation_in("Line", "sku", &field, &sent).is_none());
            note_refused_so_far(2);
            // An inner decode lists its own, and leaves the outer's alone.
            let ((), inner) = leaving_calc_rules_and_listing_them(|| {
                assert_eq!(refused_so_far(), 0);
                passing_over_under("order", || assert!(crate::refinement_violation_in("Line", "sku", &field, &sent).is_none()));
            });
            assert_eq!(inner.iter().map(|one| (one.path.as_str(), one.refused_before)).collect::<Vec<_>>(), [("order.sku", 0)]);
            assert!(crate::refinement_violation_in("Line", "[0]", &field, &sent).is_none());
        });
        let places: Vec<_> = listed.iter().map(|one| (one.path.as_str(), one.owner.as_str(), one.refused_before)).collect();
        assert_eq!(places, [("sku", "Line", 0), ("[0]", "Line", 2)]);
        assert_eq!(listed[0].raw, sent);
        // Nothing is left for the next decode, and no more than the most
        // an answer lists is ever kept.
        let ((), listed) = leaving_calc_rules_and_listing_them(|| {
            for _ in 0..crate::MOST_REFUSED + 5 {
                crate::refinement_violation_in("Line", "sku", &field, &sent);
            }
        });
        assert_eq!(listed.len(), crate::MOST_REFUSED);
        assert_eq!(refused_so_far(), 0);
    }
}
