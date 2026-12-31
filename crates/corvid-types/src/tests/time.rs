//! B06 `Duration` and `Instant` in the checker: the operator table,
//! the refusal of unit-less numbers, the type method on `Instant`, and
//! the boundaries time may and may not cross before its JSON slice.

use super::check;
use crate::errors::TypeErrorKind;

fn kinds(src: &str) -> Vec<TypeErrorKind> {
    check(src).errors.into_iter().map(|e| e.kind).collect()
}

fn assert_clean(src: &str) {
    let checked = check(src);
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
}

#[test]
fn the_operator_table_typechecks() {
    assert_clean(
        "agent main(start: Instant, end: Instant, step: Duration, count: Int) -> Bool:
    span: Duration = end - start
    total: Duration = step * count + count * step - step / 2
    finish: Instant = start + total
    earlier: Instant = total + start - step
    back = -step
    return finish > earlier and span >= total and back.abs() == step and start != end
",
    );
}

#[test]
fn a_bare_number_has_no_unit() {
    let errors = check("agent main(step: Duration) -> Duration:\n    return step + 30\n").errors;
    let error = errors
        .iter()
        .find(|e| matches!(&e.kind, TypeErrorKind::TimeOperatorMismatch { left, right, .. } if left == "Duration" && right == "Int"))
        .unwrap_or_else(|| panic!("got {errors:?}"));
    assert!(error.kind.hint().unwrap().contains("no unit"));
    let errors = kinds("agent main(at: Instant) -> Instant:\n    return at + 1000\n");
    assert!(errors.iter().any(|kind| matches!(kind, TypeErrorKind::TimeOperatorMismatch { .. })), "got {errors:?}");
}

/// A map's item takes the operators its type has, and what they give must be
/// what the map holds.
#[test]
fn a_maps_time_takes_the_operators_a_time_has() {
    let changed = |body: &str| kinds(&format!("agent main(spent: Map<String, Duration>, seen: Map<String, Instant>, lap: Duration, at: Instant) -> Nothing:
    {body}
"));
    for body in ["spent[\"a\"] += lap", "spent[\"a\"] -= lap", "spent[\"a\"] *= 2", "spent[\"a\"] /= 2", "seen[\"a\"] += lap", "seen[\"a\"] -= lap"] {
        assert_eq!(changed(body), [], "{body}");
    }
    for body in ["spent[\"a\"] += 30", "seen[\"a\"] += at", "spent[\"a\"] /= lap"] {
        assert!(matches!(changed(body).as_slice(), [TypeErrorKind::TimeOperatorMismatch { .. }]), "{body}: {:?}", changed(body));
    }
    // A time from outside stays untrusted, as beside a plain `Duration`.
    let untrusted = "effect web:
    data: untrusted

tool measured() -> Duration uses web

agent main(spent: Map<String, Duration>) -> Nothing uses web:
    spent[\"a\"] += measured()
";
    assert!(matches!(kinds(untrusted).as_slice(), [TypeErrorKind::TypeMismatch { expected, got, .. }] if expected == "Duration" && got == "Tainted<Duration>"), "{:?}", kinds(untrusted));
    // Two instants give the `Duration` between them, which this map does
    // not hold.
    assert!(matches!(changed("seen[\"a\"] -= at").as_slice(), [TypeErrorKind::TypeMismatch { expected, got, .. }] if expected == "Instant" && got == "Duration"));
}

#[test]
fn instants_subtract_but_do_not_add() {
    let errors = kinds("agent main(a: Instant, b: Instant) -> Instant:\n    return a + b\n");
    assert!(errors.iter().any(|kind| matches!(kind, TypeErrorKind::TimeOperatorMismatch { .. })), "got {errors:?}");
    let errors = kinds("agent main(a: Duration, b: Duration) -> Duration:\n    return a / b\n");
    assert!(errors.iter().any(|kind| matches!(kind, TypeErrorKind::TimeOperatorMismatch { .. })), "got {errors:?}");
    let errors = kinds("agent main(a: Duration, b: Instant) -> Bool:\n    return a < b\n");
    assert!(errors.iter().any(|kind| matches!(kind, TypeErrorKind::TimeOperatorMismatch { .. })), "got {errors:?}");
}

#[test]
fn methods_and_parsing_typecheck() {
    assert_clean(
        "agent main(text: String, d: Duration, at: Instant) -> Int:
    parsed = text.parse_duration()
    moment = text.parse_instant()
    label = d.to_string() + at.to_string()
    from_epoch = Instant.from_epoch_milliseconds(1700000000000)
    return d.whole_nanoseconds() + d.whole_microseconds() + d.whole_milliseconds() + d.whole_seconds() + d.whole_minutes() + d.whole_hours() + at.epoch_milliseconds() + from_epoch.epoch_milliseconds() + label.length()
",
    );
    let errors = kinds("agent main(d: Duration) -> Int:\n    return d.whole_days()\n");
    assert!(!errors.is_empty(), "a day is not a Duration unit");
    let errors = kinds("agent main() -> Instant:\n    return Instant.from_epoch_milliseconds(\"soon\")\n");
    assert!(errors.iter().any(|kind| matches!(kind, TypeErrorKind::TypeMismatch { .. })), "got {errors:?}");
}

/// A duration literal in a `match` pattern is held to the rules it has in
/// an expression: an exact duration matches a `Duration`, a calendar unit
/// is the same error, and against a subject that is not a `Duration` it
/// is a mismatch.
#[test]
fn a_duration_literal_pattern_is_checked_like_the_literal() {
    assert_clean("agent main(d: Duration) -> Int:\n    return match d:\n        90 seconds -> 1\n        1.5 hours -> 2\n        _ -> 0\n");
    let errors = kinds("agent main(d: Duration) -> Int:\n    return match d:\n        2 days -> 1\n        _ -> 0\n");
    assert!(errors.iter().any(|kind| matches!(kind, TypeErrorKind::DurationLiteralInvalid { .. })), "a day has no fixed length: {errors:?}");
    let errors = kinds("agent main(n: Int) -> Int:\n    return match n:\n        90 seconds -> 1\n        _ -> 0\n");
    assert!(errors.iter().any(|kind| matches!(kind, TypeErrorKind::TypeMismatch { .. })), "a duration is not an Int: {errors:?}");
}
