//! A method called on a value whose type is already in error gets no
//! second error. Found by a tester on 2026-12-16: a table's field renamed
//! in one place gave the right error and then "`<unknown>` has no method
//! `to_string`", whose help talked about `extend`.

use corvid_driver::compile;

fn errors(source: &str) -> Vec<(&'static str, String)> {
    compile(source).diagnostics.into_iter().map(|d| (d.code, d.message)).collect()
}

const A_FIELD_THAT_DOES_NOT_EXIST: &str = r#"type Loan:
    title: String

agent name_of(loan: Loan) -> String:
    return loan.name.to_string()
"#;

#[test]
fn a_method_on_a_missing_field_reports_the_field_alone() {
    let errors = errors(A_FIELD_THAT_DOES_NOT_EXIST);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(errors[0].0, "E0202", "{errors:#?}");
    assert!(!errors[0].1.contains("<unknown>"), "{errors:#?}");
}

#[test]
fn a_method_that_does_not_exist_on_a_known_type_is_still_an_error() {
    let source = "type Loan:\n    title: String\n\nagent name_of(loan: Loan) -> String:\n    return loan.title.shout()\n";
    let errors = errors(source);
    assert!(errors.iter().any(|(code, message)| *code == "E0240" && message.contains("has no method `shout`")), "{errors:#?}");
}
