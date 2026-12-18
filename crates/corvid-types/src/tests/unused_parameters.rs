//! A parameter its function never reads is warned about, when the
//! program itself calls the function (readiness 191). What is called from
//! outside with a signature it does not choose (an action, a page's event
//! handler, an approver, `main`) is not, and `_name` says "unused on
//! purpose".

use super::check;
use crate::errors::TypeWarningKind;

fn unused(src: &str) -> Vec<(String, String)> {
    check(src)
        .warnings
        .into_iter()
        .filter_map(|warning| match warning.kind {
            TypeWarningKind::UnusedParameter { function, parameter } => Some((function, parameter)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_parameter_a_called_function_never_reads_is_warned_about() {
    let src = "\
calc total(price: Int, quantity: Int, note: String) -> Int:
    return price * quantity

agent main() -> Int:
    return total(3, 4, \"gift\")
";
    assert_eq!(unused(src), vec![("total".to_string(), "note".to_string())]);
    let warning = check(src).warnings.into_iter().find(|w| matches!(w.kind, TypeWarningKind::UnusedParameter { .. })).unwrap();
    assert_eq!(warning.kind.code(), "W0214");
    assert_eq!(warning.kind.hint().as_deref(), Some("remove it, or name it `_note` to say it is unused on purpose"));
}

#[test]
fn an_underscore_says_unused_on_purpose() {
    let src = "\
calc total(price: Int, _reason: String) -> Int:
    return price

agent main() -> Int:
    return total(3, \"x\")
";
    assert!(unused(src).is_empty(), "{:?}", unused(src));
}

#[test]
fn what_is_called_from_outside_keeps_its_signature() {
    let src = "\
agent reset_pages(current: Int) -> Int:
    return 0

action ping(label: String) -> String requires anyone:
    return \"pong\"
";
    assert!(unused(src).is_empty(), "an entry point and an action are not warned about: {:?}", unused(src));
}
