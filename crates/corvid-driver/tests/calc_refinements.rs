//! A calc as a field's refinement (calc refinements, slice 1;
//! `docs/proposals/calc-refinements.md`): `sku: String where valid_sku
//! else "..."`. Every value of the field satisfies the calc, wherever the
//! interpreter builds one, with the author's message; a constant that
//! breaks it is a compile error; and a tier that cannot run the rule yet
//! refuses, by name, instead of skipping it.

use corvid_driver::{compile_to_ir, native_ability, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

const SHOP: &str = "
calc valid_sku(s: String) -> Bool:
    return s.starts_with(\"SKU-\") and s.length() == 10

calc even(n: Int) -> Bool:
    return n % 2 == 0

type Order:
    sku: String where valid_sku else \"Use the format SKU-123456\"
    pairs: Int where even

type Shipment:
    | Boxed(sku: String where valid_sku, weight: Int)
    | Loose
";

fn errors(body: &str) -> Vec<String> {
    match compile_to_ir(&format!("{SHOP}\n{body}")) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|e| format!("[{}] {}", e.code, e.message)).collect(),
    }
}

/// Run `main(sku, pairs)` of a program of [`SHOP`] and `body`.
async fn run(body: &str, sku: &str, pairs: i64) -> Result<Value, String> {
    let ir = compile_to_ir(&format!("{SHOP}\n{body}")).unwrap_or_else(|e| panic!("must compile: {e:#?}"));
    run_ir_with_runtime(&ir, Some("main"), vec![Value::String(sku.into()), Value::Int(pairs)], &Runtime::builder().build())
        .await
        .map_err(|e| e.to_string())
}

#[tokio::test]
async fn a_value_built_in_code_is_held_to_its_fields_rule() {
    let build = "agent main(sku: String, pairs: Int) -> String:\n    return Order(sku, pairs).sku\n";
    assert_eq!(run(build, "SKU-123456", 2).await.unwrap(), Value::String("SKU-123456".into()));

    // Refused with the author's message, the field and the value.
    let refused = run(build, "sku 1", 2).await.unwrap_err();
    assert!(refused.contains("`Order.sku`: Use the format SKU-123456"), "{refused}");
    assert!(refused.contains("\"sku 1\"") && refused.contains("`valid_sku` refuses"), "{refused}");

    // With no message, the rule is named.
    let refused = run(build, "SKU-123456", 3).await.unwrap_err();
    assert!(refused.contains("`Order.pairs` must satisfy `even`, and this value does not: 3"), "{refused}");

    // A variant's payload field.
    let boxed = "agent main(sku: String, pairs: Int) -> Int:\n    return match Boxed(sku, pairs):\n        Boxed(_, weight) -> weight\n        Loose -> 0\n";
    assert_eq!(run(boxed, "SKU-123456", 7).await.unwrap(), Value::Int(7));
    assert!(run(boxed, "nope", 7).await.unwrap_err().contains("`Boxed.sku` must satisfy `valid_sku`"));

    // A record literal, and an update of one.
    let literal = "agent main(sku: String, pairs: Int) -> String:\n    base = Order { sku: \"SKU-000000\", pairs: 2 }\n    return Order { sku: sku, ..base }.sku\n";
    assert_eq!(run(literal, "SKU-123456", 0).await.unwrap(), Value::String("SKU-123456".into()));
    assert!(run(literal, "short", 0).await.unwrap_err().contains("`Order.sku`: Use the format SKU-123456"));

    // A field assigned after the record is built.
    let assign = "agent main(sku: String, pairs: Int) -> String:\n    order = Order(\"SKU-000000\", 2)\n    order.sku = sku\n    return order.sku\n";
    assert_eq!(run(assign, "SKU-123456", 0).await.unwrap(), Value::String("SKU-123456".into()));
    assert!(run(assign, "short", 0).await.unwrap_err().contains("`Order.sku`: Use the format SKU-123456"));
}

/// A form marks a text field `required` when its rule refuses empty
/// text, as the compiler finds by running the rule on it, and only then:
/// a browser refuses what the server would and nothing more.
#[tokio::test]
async fn a_form_requires_a_field_whose_rule_refuses_empty_text() {
    let form = "
calc short(s: String) -> Bool:
    return s.length() <= 40

type Label:
    sku: String where valid_sku
    note: String where short

action add_label(label: Label) -> String requires anyone:
    return label.sku

agent main(sku: String, pairs: Int) -> String:
    return form_for(add_label, \"Add\")
";
    let Value::String(drawn) = run(form, "", 0).await.unwrap() else { panic!("a form is text") };
    // `valid_sku(\"\")` is false: the field cannot be sent empty.
    assert!(drawn.contains(r#"<input required data-corvid-refused="This value is not accepted." name="sku">"#), "{drawn}");
    // `short(\"\")` is true: empty text is the server's to accept.
    assert!(drawn.contains(r#"<input name="note">"#), "{drawn}");
}

/// The compiler runs the rule on a constant, as it runs any calc.
#[test]
fn a_constant_that_breaks_the_rule_is_a_compile_error() {
    let found = errors("agent main() -> String:\n    return Order(\"sku 1\", 2).sku\n");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("[E0269] `Order(\"sku 1\", 2)") && found[0].contains("Use the format SKU-123456"), "{}", found[0]);
    assert!(errors("agent main() -> String:\n    return Order(\"SKU-123456\", 2).sku\n").is_empty());
}

#[test]
fn a_rule_must_be_a_calc_of_the_fields_type_that_returns_bool() {
    let one = |declarations: &str| {
        let found = errors(declarations);
        assert_eq!(found.len(), 1, "{declarations}: {found:#?}");
        found.into_iter().next().unwrap()
    };
    assert!(one("type T:\n    a: String where nothing_here\n").contains("there is no calc `nothing_here`"));
    assert!(one("agent helper(s: String) -> Bool:\n    return true\n\ntype T:\n    a: String where helper\n").contains("`helper` is not a calc"));
    assert!(one("type T:\n    a: String where even\n").contains("`even` takes a `Int`, and the field is a `String`"));
    assert!(one("calc size(s: String) -> Int:\n    return s.length()\n\ntype T:\n    a: String where size\n").contains("`size` returns `Int`; a rule returns `Bool`"));
    assert!(one("calc both(a: String, b: String) -> Bool:\n    return a == b\n\ntype T:\n    a: String where both\n").contains("takes 2 parameters; a rule takes the one value it judges"));
    // Narrowed for now, by name: a parameter's rule.
    // It names every rule a parameter does take, not only a range.
    let on_a_parameter = one("agent take(sku: String where valid_sku) -> String:\n    return sku\n");
    assert!(on_a_parameter.contains("a parameter cannot be refined by a calc yet"), "{on_a_parameter}");
    for works in ["`where between(1, 50)`", "`where len_between(1, 80)`", "`where not_blank`"] {
        assert!(on_a_parameter.contains(works), "{works}: {on_a_parameter}");
    }
    // The message is text.
    assert!(one("type T:\n    a: String where valid_sku else 3\n").contains("the message for a refused value"));
}

/// A rule that loops is stopped, with an error that names it; it cannot
/// hang the run.
#[tokio::test]
async fn a_rule_that_never_finishes_ends_the_run_with_its_name() {
    let source = "
calc stuck(n: Int) -> Bool:
    i = 0
    while true:
        i = i + 1
    return true

type Job:
    id: Int where stuck

agent main(id: Int) -> Int:
    return Job(id).id
";
    let ir = compile_to_ir(source).unwrap_or_else(|e| panic!("{e:#?}"));
    let stopped = run_ir_with_runtime(&ir, Some("main"), vec![Value::Int(1)], &Runtime::builder().build()).await.unwrap_err().to_string();
    assert!(stopped.contains("`Job.id`: the rule `stuck` did not finish for this value"), "{stopped}");
}

/// A rule's budget is 1,000,000 rounds: its own body is one, and each
/// pass of a loop is one, however many expressions the pass evaluates.
/// Native code counts the same rounds, so both stop a rule at the same
/// value.
///
/// Run on a stack the size the command line gives the interpreter, as a
/// nested call takes more of it than a test thread has.
#[test]
fn a_rule_is_given_a_million_rounds_and_sixteen_nested_calls() {
    let source = "
calc passes(n: Int) -> Bool:
    i = 0
    while i < n:
        i = i + 1
    return true

calc down(n: Int) -> Bool:
    if n == 0:
        return true
    return down(n - 1)

calc nests(n: Int) -> Bool:
    return down(n)

type Job:
    id: Int where passes

type Tree:
    depth: Int where nests

agent job(id: Int) -> Int:
    return Job(id).id

agent tree(depth: Int) -> Int:
    return Tree(depth).depth
";
    let ir = compile_to_ir(source).unwrap_or_else(|e| panic!("{e:#?}"));
    let run = move |agent: &'static str, n: i64| -> Result<Value, String> {
        let ir = ir.clone();
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let runtime = Runtime::builder().build();
                tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
                    run_ir_with_runtime(&ir, Some(agent), vec![Value::Int(n)], &runtime).await.map_err(|e| e.to_string())
                })
            })
            .unwrap()
            .join()
            .unwrap()
    };
    // The body and 999,999 passes: every round of the budget.
    assert!(run("job", 999_999).is_ok());
    let stopped = run("job", 1_000_000).unwrap_err();
    assert!(stopped.contains("`Job.id`: the rule `passes` did not finish for this value"), "{stopped}");
    // `down(15)` nests sixteen calls under the rule; `down(16)` one more.
    assert!(run("tree", 15).is_ok());
    let stopped = run("tree", 16).unwrap_err();
    assert!(stopped.contains("`Tree.depth`: the rule `nests` did not finish for this value"), "{stopped}");
}

/// Native code builds a program that takes a rule-checked record from
/// outside as well as one that builds it: where a value is decoded, both
/// engines' decoders refuse it alike (`a_jobs_calc_checked_argument_is_refused_alike`,
/// `a_calc_checked_answer_is_refused_alike`), so nothing is left to refuse.
#[test]
fn a_native_build_that_decodes_a_rule_is_not_refused() {
    let ir = compile_to_ir(&format!("{SHOP}\nagent main(order: Order) -> String:\n    return order.sku\n")).unwrap();
    assert_eq!(native_ability(&ir), Ok(()));
    let built = compile_to_ir(&format!("{SHOP}\nagent main(sku: String) -> String:\n    return Order(sku, 2).sku\n")).unwrap();
    assert_eq!(native_ability(&built), Ok(()));
}

const KITCHEN: &str = "
calc money_amount(d: Decimal) -> Bool:
    return d > 0 and d.scale() <= 2

database kitchen:
    engine: sqlite
    location: \"kitchen.db\"
";

/// A table's row runs no rule of your own yet, on either engine: every
/// row read back was refused, for a value the rule accepts. Until a row
/// runs the rule, the check refuses the column and says where the rule
/// goes; the built-in rules stay on a column, and a rule of your own
/// stays on the record a form or an action takes.
#[test]
fn a_rule_of_your_own_on_a_tables_column_is_refused_at_the_column() {
    let check = |declarations: &str| match compile_to_ir(&format!("{KITCHEN}\n{declarations}")) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|e| format!("[{}] {}", e.code, e.message)).collect::<Vec<_>>(),
    };
    let found = check("table Recipe:\n    key id: Int numbered\n    batch_cost: Decimal where money_amount else \"Write a cost with at most two decimal places\"\n");
    assert_eq!(
        found,
        ["[E0404] field `batch_cost` on `Recipe`: a table's row cannot run a rule of your own yet, so `where money_amount` cannot go on a column. \
          Write the rule on the record a form or an action takes, `type NewRecipe:` with `batch_cost: Decimal where money_amount`, and make the row from it; \
          a range, a length and `not_blank` work on a column"]
    );
    // The built-in rules on a column, and the rule on the record beside it.
    let found = check(
        "table Recipe:\n    key id: Int numbered\n    name: String where len_between(1, 80) and not_blank\n    servings: Int where between(1, 500)\n    batch_cost: Decimal\n\n\
         type NewRecipe:\n    name: String where len_between(1, 80) and not_blank\n    batch_cost: Decimal where money_amount else \"Write a cost with at most two decimal places\"\n",
    );
    assert!(found.is_empty(), "{found:#?}");
}
