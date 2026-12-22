//! A constant that breaks a rule is refused while compiling in two ways:
//! written as a literal, the checker refuses it (E0402 for a field, E0406
//! for a parameter); built by a constant call to a calc, the compiler runs
//! the call and refuses it (E0269). Both say the one sentence a run stops
//! with, written by `corvid_ast::rule_refusal` (and `argument_refusal`):
//! the author's `else` words when the rule has them, the rule's own
//! sentence when it has none (readiness item 244).

use corvid_driver::compile_to_ir;

const PROGRAM: &str = "
type Order:
    name: String where len_between(1, 10) and not_blank
    quantity: Int where between(1, 99)
    total: Decimal where between(0.01, 1000) and at_most_places(2)
    note: String where len_between(1, 20) else \"Write a note of up to 20 letters\"
    count: Int where between(1, 9) else \"Order 1 to 9\"

calc order(name: String, quantity: Int, total: Decimal, note: String, count: Int) -> Order:
    return Order(name, quantity, total, note, count)

calc limited(limit: Int where between(1, 50) else \"Ask for 1 to 50\") -> Int:
    return limit

calc plain(limit: Int where between(1, 50)) -> Int:
    return limit

calc through_limited(n: Int) -> Int:
    return limited(n)

calc through_plain(n: Int) -> Int:
    return plain(n)
";

/// The one error an agent returning `expression` of type `returns` gives,
/// as its code and its message.
fn refusal(returns: &str, expression: &str) -> (String, String) {
    let source = format!("{PROGRAM}\nagent main() -> {returns}:\n    return {expression}\n");
    let errors = match compile_to_ir(&source) {
        Ok(_) => panic!("`{expression}` compiled"),
        Err(errors) => errors,
    };
    assert_eq!(errors.len(), 1, "`{expression}`: {errors:#?}");
    let error = errors.into_iter().next().unwrap();
    (error.code.to_string(), error.message)
}

/// Each value, written as a literal and built by a constant call, is told
/// with the same sentence; the constant call's error says which call
/// before it.
#[test]
fn a_literal_and_a_constant_call_that_break_a_rule_say_one_sentence() {
    let good = ["\"Ana\"", "5", "12.50", "\"a note\"", "3"];
    let cases: [(usize, &str, &str); 7] = [
        (0, "\"   \"", "`Order.name` must be len_between(1, 10) and not_blank, but this value is \"   \""),
        (0, "\"\"", "`Order.name` must be len_between(1, 10) and not_blank, but this value is \"\""),
        (1, "100", "`Order.quantity` must be between(1, 99), but this value is 100"),
        (2, "1.005", "`Order.total` must be between(0.01, 1000) and at_most_places(2), but this value is 1.005"),
        (2, "0.001", "`Order.total` must be between(0.01, 1000) and at_most_places(2), but this value is 0.001"),
        (3, "\"\"", "`Order.note`: Write a note of up to 20 letters (this value is \"\", which `len_between(1, 20)` refuses)"),
        (4, "10", "`Order.count`: Order 1 to 9 (this value is 10, which `between(1, 9)` refuses)"),
    ];
    for (at, value, sentence) in cases {
        let mut args = good;
        args[at] = value;
        let args = args.join(", ");

        let literal = refusal("Order", &format!("Order({args})"));
        assert_eq!(literal, ("E0402".to_string(), sentence.to_string()), "the literal `Order({args})`");

        let call = format!("order({args})");
        let built = refusal("Order", &call);
        assert_eq!(built, ("E0269".to_string(), format!("`{call}` can never succeed: {sentence}")), "the constant call `{call}`");
    }

    // A parameter's rule, with the author's words and without.
    let parameters = [
        ("limited", "`limit`: Ask for 1 to 50 (this value is 500, which `between(1, 50)` refuses, in this call to `limited`)"),
        ("plain", "`limit` is 500, outside `between(1, 50)`, in this call to `plain`"),
    ];
    for (callable, sentence) in parameters {
        let literal = refusal("Int", &format!("{callable}(500)"));
        assert_eq!(literal, ("E0406".to_string(), sentence.to_string()), "the literal argument to `{callable}`");

        let call = format!("through_{callable}(500)");
        let built = refusal("Int", &call);
        assert_eq!(built, ("E0269".to_string(), format!("`{call}` can never succeed: {sentence}")), "the constant call `{call}`");
    }
}
