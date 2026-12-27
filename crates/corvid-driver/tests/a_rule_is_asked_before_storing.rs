//! `Type.field.check(value)` on the interpreter: a field's rule, asked
//! before a value is stored (`docs/proposals/ask-a-rule-before-storing.md`).
//!
//! A value the rule takes comes back as `Ok(value)`. A value it refuses
//! comes back as `Err(Refused)`, holding the field, the rule as the
//! source writes it, the sentence a refused input of that rule is told,
//! and the value. A built-in rule and a calc rule answer the same way,
//! `?` hands the refusal on, and nothing that stopped the run before
//! stops any differently: a record built with the same value still stops.
//!
//! Native code does not build `check` yet: it is refused by name, and
//! the program still runs on the interpreter.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

const TYPES: &str = "
calc valid_sku(s: String) -> Bool:
    return s.starts_with(\"SKU-\") and s.length() == 10

calc even(n: Int) -> Bool:
    return n % 2 == 0

type Person:
    name: String where len_between(2, 60)
    points: Int where between(1, 9)
    tags: List<String> where len_between(1, 2)
    nick: Option<String> where len_between(2, 8)
    price: Decimal where between(0.50, 20.00)

type Order:
    sku: String where valid_sku else \"Use the format SKU-123456\"
    lots: Int where even
    title: String where len_between(1, 8) else \"Give the order a short title\"
";

async fn run(body: &str, args: Vec<Value>) -> Result<Value, String> {
    let ir = compile_to_ir(&format!("{TYPES}\n{body}")).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    run_ir_with_runtime(&ir, Some("main"), args, &Runtime::builder().build()).await.map_err(|e| e.to_string())
}

fn text(value: &str) -> Value {
    Value::String(std::sync::Arc::from(value))
}

/// The four fields of a returned refusal, in the order the type lists them.
fn refusal(value: &Value) -> [String; 4] {
    let Value::ResultErr(error) = value else { panic!("not an `Err`: {value:?}") };
    let Value::Struct(record) = error.get() else { panic!("not a record: {value:?}") };
    assert_eq!(record.type_name(), "Refused");
    ["field", "rule", "message", "found"].map(|field| match record.get_field(field) {
        Some(Value::String(text)) => text.to_string(),
        other => panic!("`{field}` is {other:?}"),
    })
}

fn kept(value: &Value) -> Value {
    let Value::ResultOk(kept) = value else { panic!("not an `Ok`: {value:?}") };
    kept.get()
}

const ASK_NAME: &str = "agent main(name: String) -> Result<String, Refused>:\n    return Person.name.check(name.trim().to_upper())\n";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_value_the_rule_takes_comes_back() {
    let answer = run(ASK_NAME, vec![text(" ada ")]).await.unwrap();
    assert_eq!(kept(&answer), text("ADA"));
    // Each bound is inside the rule.
    assert_eq!(kept(&run(ASK_NAME, vec![text("ab")]).await.unwrap()), text("AB"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_value_a_built_in_rule_refuses_is_a_refusal_with_its_four_fields() {
    let answer = run(ASK_NAME, vec![text(" a ")]).await.unwrap();
    assert_eq!(refusal(&answer), ["name", "len_between(2, 60)", "Write text of 2 to 60 characters.", "\"A\""].map(str::to_string));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_kind_of_built_in_rule_says_its_own_sentence() {
    let points = "agent main(n: Int) -> Result<Int, Refused>:\n    return Person.points.check(n)\n";
    assert_eq!(kept(&run(points, vec![Value::Int(9)]).await.unwrap()), Value::Int(9));
    assert_eq!(
        refusal(&run(points, vec![Value::Int(30)]).await.unwrap()),
        ["points", "between(1, 9)", "Write a number between 1 and 9.", "30"].map(str::to_string)
    );

    // A list is measured, and shown, by its length.
    let tags = "agent main(extra: String) -> Result<List<String>, Refused>:\n    tags: List<String> = [\"a\", \"b\"]\n    if extra != \"\":\n        tags.append(extra)\n    return Person.tags.check(tags)\n";
    assert_eq!(
        refusal(&run(tags, vec![text("c")]).await.unwrap()),
        ["tags", "len_between(1, 2)", "Send a list of 1 to 2 items.", "a list of 3 items"].map(str::to_string)
    );
    assert!(matches!(run(tags, vec![text("")]).await.unwrap(), Value::ResultOk(_)));

    // A rule on an `Option` holds the value it holds, and passes `None`.
    let nick = "agent main(nick: String) -> Result<Option<String>, Refused>:\n    if nick == \"\":\n        return Person.nick.check(None)\n    return Person.nick.check(Some(nick))\n";
    assert!(matches!(run(nick, vec![text("")]).await.unwrap(), Value::ResultOk(_)));
    assert_eq!(
        refusal(&run(nick, vec![text("x")]).await.unwrap()),
        ["nick", "len_between(2, 8)", "Write text of 2 to 8 characters.", "\"x\""].map(str::to_string)
    );

    // A `Decimal` is compared exactly and shown as the number it is. A
    // constant is asked like any other value: the answer is the refusal,
    // not a compile error.
    let price = "agent main(low: Bool) -> Result<Decimal, Refused>:\n    if low:\n        return Person.price.check(0.49)\n    return Person.price.check(0.50)\n";
    assert!(matches!(run(price, vec![Value::Bool(false)]).await.unwrap(), Value::ResultOk(_)));
    assert_eq!(
        refusal(&run(price, vec![Value::Bool(true)]).await.unwrap()),
        ["price", "between(0.50, 20.00)", "Write a number between 0.50 and 20.00.", "0.49"].map(str::to_string)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_calc_rule_is_run_and_its_refusal_carries_the_authors_words() {
    let sku = "agent main(sku: String) -> Result<String, Refused>:\n    return Order.sku.check(sku)\n";
    assert_eq!(kept(&run(sku, vec![text("SKU-123456")]).await.unwrap()), text("SKU-123456"));
    assert_eq!(
        refusal(&run(sku, vec![text("sku 1")]).await.unwrap()),
        ["sku", "valid_sku", "Use the format SKU-123456", "\"sku 1\""].map(str::to_string)
    );
    // A calc rule with no words says the sentence a refused input gets.
    let lots = "agent main(n: Int) -> Result<Int, Refused>:\n    return Order.lots.check(n)\n";
    assert_eq!(kept(&run(lots, vec![Value::Int(4)]).await.unwrap()), Value::Int(4));
    assert_eq!(refusal(&run(lots, vec![Value::Int(3)]).await.unwrap()), ["lots", "even", "This value is not accepted.", "3"].map(str::to_string));
    // A built-in rule's own words are said in place of its sentence.
    let title = "agent main(title: String) -> Result<String, Refused>:\n    return Order.title.check(title)\n";
    assert_eq!(
        refusal(&run(title, vec![text("far too long a title")]).await.unwrap()),
        ["title", "len_between(1, 8)", "Give the order a short title", "\"far too long a title\""].map(str::to_string)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_question_mark_hands_the_refusal_on() {
    let body = "agent tidy(name: String) -> Result<String, Refused>:\n    kept = Person.name.check(name.trim())?\n    return Ok(kept + \"!\")\n\nagent main(name: String) -> Result<String, Refused>:\n    shout = tidy(name)?\n    return Ok(shout.to_upper())\n";
    assert_eq!(kept(&run(body, vec![text(" ada ")]).await.unwrap()), text("ADA!"));
    assert_eq!(
        refusal(&run(body, vec![text(" a ")]).await.unwrap()),
        ["name", "len_between(2, 60)", "Write text of 2 to 60 characters.", "\"a\""].map(str::to_string)
    );
}

/// A program reads a refusal's fields, and returns several as a list.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_program_reads_a_refusal_and_returns_several() {
    let read = "agent main(name: String) -> String:\n    return match Person.name.check(name):\n        Ok(kept) -> kept\n        Err(refused) -> refused.field + \"|\" + refused.rule + \"|\" + refused.message + \"|\" + refused.found\n";
    assert_eq!(run(read, vec![text("a")]).await.unwrap(), text("name|len_between(2, 60)|Write text of 2 to 60 characters.|\"a\""));

    let several = "agent main(name: String) -> Result<String, List<Refused>>:\n    return match Person.name.check(name):\n        Ok(kept) -> Ok(kept)\n        Err(one) -> Err([one, one])\n";
    let Value::ResultErr(list) = run(several, vec![text("a")]).await.unwrap() else { panic!("an `Err`") };
    let Value::List(list) = list.get() else { panic!("a list") };
    assert_eq!(list.len(), 2);
}

/// Asking changes nothing about what stops: the same value put straight
/// into a record still stops the run, with the sentence it always had.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_value_nobody_asked_about_still_stops_the_run() {
    let direct = "type Card:\n    points: Int where between(1, 9)\n\nagent main(n: Int) -> Int:\n    asked = Card.points.check(n)\n    card = Card(n)\n    return card.points\n";
    let ir = compile_to_ir(direct).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let runtime = Runtime::builder().build();
    assert_eq!(run_ir_with_runtime(&ir, Some("main"), vec![Value::Int(5)], &runtime).await.map_err(|e| e.to_string()), Ok(Value::Int(5)));
    let stopped = run_ir_with_runtime(&ir, Some("main"), vec![Value::Int(30)], &runtime).await.unwrap_err().to_string();
    assert!(stopped.contains("`Card.points`: Write a number between 1 and 9 (this value is 30, which `between(1, 9)` refuses)"), "{stopped}");
}

/// Native code does not build `check` yet. It says so by name, with what
/// runs the program today, and never builds it as something weaker.
#[test]
fn native_code_refuses_check_by_name() {
    let ir = compile_to_ir(&format!("{TYPES}\n{ASK_NAME}")).unwrap_or_else(|errors| panic!("{errors:#?}"));
    let refused = corvid_driver::native_ability(&ir).expect_err("`check` is not native yet");
    assert_eq!(
        refused.to_string(),
        "program asks a rule with `Person.name.check(...)`, which is not built for native code yet; it runs on the interpreter (`corvid run --target interp`) and with `corvid serve`"
    );
}
