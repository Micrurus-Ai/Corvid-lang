//! An effect that cannot be undone says who may perform it
//! (docs/proposals/an-irreversible-effect-says-who-decides.md, market
//! readiness item 91): `reversible: false` with no `trust:` is warned at the
//! declaration (W0104), used or not; any written trust settles it; and
//! `trust: human_required` makes each call an approval step (E0109), as `dangerous`
//! does.

use super::check;

fn warned(program: &str) -> Vec<String> {
    check(program).warnings.iter().filter(|w| w.kind.code() == "W0104").map(|w| w.kind.message()).collect()
}

fn error_codes(program: &str) -> Vec<String> {
    check(program).errors.iter().map(|e| e.kind.code().to_string()).collect()
}

/// A shop that refunds a payment: `send_money` cannot be undone, and an
/// agent calls the tool that uses it, with `body` before the call.
fn refund(dimensions: &str, body: &str) -> String {
    format!(
        "effect send_money:\n{dimensions}\ntool pay(recipient: String, amount: Int) -> String uses send_money\n\nagent refund(recipient: String, amount: Int) -> String:\n{body}    return pay(recipient, amount)\n"
    )
}

#[test]
fn an_irreversible_effect_that_does_not_say_who_decides_is_warned_by_name() {
    let program = refund("    reversible: false\n", "");
    assert_eq!(
        warned(&program),
        ["the effect `send_money` cannot be undone (`reversible: false`) and does not say who may perform it, so any tool or agent that uses it runs it with nobody asked"]
    );
    assert!(error_codes(&program).is_empty(), "it still compiles, as it did: {:?}", error_codes(&program));
}

#[test]
fn an_approve_at_one_call_does_not_settle_it_for_the_next_caller() {
    let program = refund("    reversible: false\n", "    approve Pay(recipient, amount)\n");
    assert_eq!(warned(&program).len(), 1, "{:?}", warned(&program));
}

#[test]
fn an_unused_irreversible_effect_is_warned_too() {
    assert_eq!(warned("effect drop_table:\n    reversible: false\n").len(), 1);
}

#[test]
fn a_person_deciding_makes_each_call_an_approval_step() {
    let dims = "    reversible: false\n    trust: human_required\n";
    let without = refund(dims, "");
    assert!(warned(&without).is_empty(), "{:?}", warned(&without));
    assert_eq!(error_codes(&without), ["E0109"], "a call nobody approved is refused");
    let with = refund(dims, "    approve Pay(recipient, amount)\n");
    assert!(warned(&with).is_empty() && error_codes(&with).is_empty(), "{:?} {:?}", warned(&with), error_codes(&with));
}

#[test]
fn a_written_autonomous_choice_runs_with_nobody_asked_and_is_not_warned() {
    for trust in ["autonomous", "supervisor_required", "autonomous_if_confident(0.95)"] {
        let program = refund(&format!("    trust: {trust}\n    reversible: false\n"), "    approve Pay(recipient, amount)\n");
        assert!(warned(&program).is_empty(), "{trust}: {:?}", warned(&program));
    }
    let autonomous = refund("    reversible: false\n    trust: autonomous\n", "");
    assert!(warned(&autonomous).is_empty() && error_codes(&autonomous).is_empty(), "{:?}", error_codes(&autonomous));
}

#[test]
fn an_effect_that_can_be_undone_is_unchanged() {
    for dims in ["    reversible: true\n", "    cost: $0.01\n"] {
        let program = refund(dims, "");
        assert!(warned(&program).is_empty() && error_codes(&program).is_empty(), "{dims}: {:?}", error_codes(&program));
    }
}

#[test]
fn the_warning_is_one_that_stops_compiling_later() {
    let kind = crate::TypeWarningKind::IrreversibleEffectWithoutTrust { effect: "send_money".into() };
    assert!(kind.stops_compiling());
    assert!(kind.hint().unwrap().contains("`trust: autonomous`"));
}
