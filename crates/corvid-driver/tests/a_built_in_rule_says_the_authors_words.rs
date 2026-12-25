//! A built-in rule says its author's own words, `else "..."`, as a rule of
//! the program's own does (readiness item 62a; calc refinements, slice 2).
//!
//! Each case is written once and run on the interpreter and as a built
//! binary, which stops or answers with the same sentence: a record built in
//! code, a field assigned, a call with a ruled parameter, and text read with
//! `from_json`. The words change what is said, never what the rule admits.

#[path = "support/both_engines.rs"]
mod engines;
use engines::{both_engines, stopped_with};

const TYPES: &str = "
type Order:
    quantity: Int where between(1, 99) else \"Order between 1 and 99\"
    name: String where len_between(1, 10) and not_blank else \"Give a name of up to 10 letters\"
    total: Decimal where between(0.01, 1000) and at_most_places(2) else \"Write a total up to 1000, to the cent\"
    tags: List<String> where len_between(0, 2) else \"Give at most two tags\"
    plain: Int where between(1, 9)
";

/// Reads `text` as an amount, so the value is computed and not a constant
/// the compiler would check itself.
const HELPERS: &str = "
fn amount_of(text: String) -> Decimal:
    return match text.parse_decimal():
        Ok(amount) -> amount
        Err(why) -> -1

fn count_of(text: String) -> Int:
    return match text.parse_int():
        Ok(n) -> n
        Err(why) -> -1

fn three_tags(given: String) -> List<String>:
    return [given + \"a\", \"b\", \"c\"]

agent page(limit: Int where between(1, 50) else \"Ask for 1 to 50\") -> String:
    return \"page of \" + limit.to_string()
";

/// `body` as an agent handed `given`, empty text at run time, which each
/// value is made from, so none is a constant the compiler checks itself.
fn program(body: &str) -> String {
    format!("{TYPES}{HELPERS}\nagent answer(given: String) -> String:\n{body}\nagent main() -> String:\n    return answer(\"\")\n")
}

/// A value built in code that breaks a rule with words stops the run with
/// them, the rule named after the value, on both engines; a rule without
/// words keeps its sentence. A value inside every rule is kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_value_built_in_code_stops_with_the_authors_words_on_both_engines() {
    let ok = "    order = Order(count_of(given + \"5\"), \"Ana\", amount_of(given + \"12.50\"), [\"a\"], 3)\n    return order.name + \" \" + order.total.to_string()\n";
    assert_eq!(both_engines(&program(ok)).await, Ok("Ana 12.50".to_string()));

    let cases = [
        (
            "    order = Order(count_of(given + \"100\"), \"Ana\", amount_of(given + \"12.50\"), [], 3)\n    return order.name\n",
            "`Order.quantity`: Order between 1 and 99 (this value is 100, which `between(1, 99)` refuses)",
        ),
        (
            "    order = Order(count_of(given + \"5\"), given + \"   \", amount_of(given + \"12.50\"), [], 3)\n    return order.name\n",
            "`Order.name`: Give a name of up to 10 letters (this value is \"   \", which `len_between(1, 10) and not_blank` refuses)",
        ),
        (
            "    order = Order(count_of(given + \"5\"), \"Ana\", amount_of(given + \"1.005\"), [], 3)\n    return order.name\n",
            "`Order.total`: Write a total up to 1000, to the cent (this value is 1.005, which `between(0.01, 1000) and at_most_places(2)` refuses)",
        ),
        (
            "    order = Order(count_of(given + \"5\"), \"Ana\", amount_of(given + \"12.50\"), three_tags(given), 3)\n    return order.name\n",
            "`Order.tags`: Give at most two tags (this value is a list of 3 items, which `len_between(0, 2)` refuses)",
        ),
        // Assigned to a field, the same words.
        (
            "    order = Order(count_of(given + \"5\"), \"Ana\", amount_of(given + \"12.50\"), [], 3)\n    order.quantity = count_of(given + \"0\")\n    return order.name\n",
            "`Order.quantity`: Order between 1 and 99 (this value is 0, which `between(1, 99)` refuses)",
        ),
        // A rule with no words says its own sentence, as before.
        (
            "    order = Order(count_of(given + \"5\"), \"Ana\", amount_of(given + \"12.50\"), [], count_of(given + \"10\"))\n    return order.name\n",
            "`Order.plain`: Write a number between 1 and 9 (this value is 10, which `between(1, 9)` refuses)",
        ),
        // A call with a ruled parameter.
        ("    return page(count_of(given + \"500\"))\n", "`limit`: Ask for 1 to 50 (this value is 500, which `between(1, 50)` refuses, in this call to `page`)"),
    ];
    for (body, sentence) in cases {
        let stopped = both_engines(&program(body)).await.unwrap_err();
        stopped_with(&stopped, sentence);
    }
    assert_eq!(both_engines(&program("    return page(count_of(given + \"50\"))\n")).await, Ok("page of 50".to_string()));
}

/// Text read with `from_json` is refused with the author's words, by the
/// decoder both engines share, while the keys a program reads for the rule
/// stay as they were: `expected` says the rule in words.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn from_json_refuses_with_the_authors_words_on_both_engines() {
    let body = |json: &str| {
        let json = json.replace('"', "\\\"");
        format!(
            "    return match Order.from_json(\"{json}\"):\n        Ok(order) -> \"read \" + order.name\n        Err(problem) -> problem.message + \" | \" + problem.expected\n"
        )
    };
    let read = both_engines(&program(&body(r#"{"quantity":5,"name":"Ana","total":"12.50","tags":[],"plain":3}"#))).await;
    assert_eq!(read, Ok("read Ana".to_string()));
    let cases = [
        (
            r#"{"quantity":100,"name":"Ana","total":"12.50","tags":[],"plain":3}"#,
            "`quantity`: Order between 1 and 99 (this value is 100, which `between(1, 99)` refuses) | a number between 1 and 99",
        ),
        (
            r#"{"quantity":5,"name":"","total":"12.50","tags":[],"plain":3}"#,
            "`name`: Give a name of up to 10 letters (this value is \"\", which `len_between(1, 10) and not_blank` refuses) | text of 1 to 10 characters that is not blank",
        ),
        (
            r#"{"quantity":5,"name":"Ana","total":"1.500","tags":[],"plain":3}"#,
            "`total`: Write a total up to 1000, to the cent (this value is \"1.500\", which `between(0.01, 1000) and at_most_places(2)` refuses) | a number between 0.01 and 1000 with at most 2 decimal places",
        ),
        // A rule with no words says its own sentence, the one a run stops with.
        (
            r#"{"quantity":5,"name":"Ana","total":"12.50","tags":[],"plain":30}"#,
            "`plain`: Write a number between 1 and 9 (this value is 30, which `between(1, 9)` refuses) | a number between 1 and 9",
        ),
    ];
    for (json, said) in cases {
        let answer = both_engines(&program(&body(json))).await.expect("a refusal is an answer, not a stop");
        assert_eq!(answer, said, "{json}");
    }
}
