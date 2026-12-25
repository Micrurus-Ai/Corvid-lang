//! A function value's calls count where it is called, not only where it
//! is written. A lambda written in an agent with no limits, which drains an
//! account or calls a costly prompt, used to be passed to an
//! `@trust(autonomous)` `@budget($0.10)` agent that called it, and the
//! program compiled: the effect analysis read a call of a function value as
//! doing nothing. Now a function type the source writes, `(Int) -> Int`,
//! takes only a function that computes its result, so such a lambda cannot
//! reach the limited agent; a lambda given to a built-in method such as
//! `map` still may make calls, since they count where it is written.

use super::{check, has_effect_violation};
use crate::errors::TypeErrorKind;

const MONEY: &str = "effect transfer_money:
    cost: $0.50
    trust: human_required

effect pricey_model:
    cost: $0.40

tool move_money(id: String) -> Int dangerous uses transfer_money

prompt describe(id: String) -> String uses pricey_model:
    \"Describe {id}.\"
";

fn has_effects_error(c: &crate::Checked) -> bool {
    c.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::FunctionValueHasEffects { .. }))
}

#[test]
fn a_lambda_that_drains_an_account_cannot_be_passed_to_an_autonomous_agent() {
    let checked = check(&format!(
        "{MONEY}
@trust(autonomous)
agent guarded(f: (String) -> Int, id: String) -> Int:
    return f(id)

agent main() -> Int:
    approve MoveMoney(\"acct\")
    return guarded(fn (id) -> move_money(id), \"acct\")
"
    ));
    let messages: Vec<String> = checked
        .errors
        .iter()
        .filter(|e| matches!(e.kind, TypeErrorKind::FunctionValueHasEffects { .. }))
        .map(|e| e.kind.message())
        .collect();
    assert_eq!(messages.len(), 1, "got {:?}", checked.errors);
    assert!(messages[0].contains("a call to tool `move_money`"), "{messages:?}");
    assert!(messages[0].contains("`(String) -> Int`"), "{messages:?}");
}

#[test]
fn a_lambda_that_calls_a_costly_prompt_cannot_be_passed_to_a_budgeted_agent() {
    let checked = check(&format!(
        "{MONEY}
@budget($0.10)
agent guarded(f: (String) -> String, id: String) -> String:
    return f(id)

agent main() -> String:
    return guarded(fn (id) -> describe(id), \"acct\")
"
    ));
    assert!(has_effects_error(&checked), "got {:?}", checked.errors);
}

#[test]
fn a_lambda_kept_in_a_local_first_is_refused_too() {
    let checked = check(&format!(
        "{MONEY}
@trust(autonomous)
agent guarded(f: (String) -> Int, id: String) -> Int:
    return f(id)

agent main() -> Int:
    approve MoveMoney(\"acct\")
    drain = fn (id) -> move_money(id)
    return guarded(drain, \"acct\")
"
    ));
    assert!(has_effects_error(&checked), "got {:?}", checked.errors);
    // Said once, in plain words, not as a mismatch of two equal types.
    assert!(
        !checked.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::TypeMismatch { .. })),
        "got {:?}",
        checked.errors
    );
}

#[test]
fn a_lambda_that_calls_another_one_with_effects_has_them() {
    let checked = check(&format!(
        "{MONEY}
@trust(autonomous)
agent guarded(f: (String) -> Int, id: String) -> Int:
    return f(id)

agent main() -> Int:
    approve MoveMoney(\"acct\")
    drain = fn (id) -> move_money(id)
    return guarded(fn (id) -> drain(id), \"acct\")
"
    ));
    assert!(has_effects_error(&checked), "got {:?}", checked.errors);
}

#[test]
fn a_lambda_with_effects_cannot_be_kept_in_a_record_or_returned() {
    let field = check(&format!(
        "{MONEY}
type Step:
    run: (String) -> Int

agent main() -> Int:
    approve MoveMoney(\"acct\")
    step = Step(fn (id) -> move_money(id))
    return 1
"
    ));
    assert!(has_effects_error(&field), "got {:?}", field.errors);

    let returned = check(&format!(
        "{MONEY}
agent make() -> (String) -> Int:
    drain = fn (id) -> move_money(id)
    return drain
"
    ));
    assert!(has_effects_error(&returned), "got {:?}", returned.errors);
}

#[test]
fn a_lambda_with_effects_cannot_reach_a_calc() {
    // A `calc` is pure; called with a lambda that drains an account, it
    // would not be.
    let checked = check(&format!(
        "{MONEY}
calc twice(f: (String) -> Int, id: String) -> Int:
    return f(id) + f(id)

agent main() -> Int:
    approve MoveMoney(\"acct\")
    return twice(fn (id) -> move_money(id), \"acct\")
"
    ));
    assert!(has_effects_error(&checked), "got {:?}", checked.errors);
}

#[test]
fn a_lambda_with_effects_is_not_laundered_through_an_unknown_parameter() {
    // `hand`'s parameter has no type, so it is not known what `hand` does
    // with what it is given: here, hand it to the autonomous agent.
    let checked = check(&format!(
        "{MONEY}
@trust(autonomous)
agent guarded(f: (String) -> Int, id: String) -> Int:
    return f(id)

agent main() -> Int:
    approve MoveMoney(\"acct\")
    hand = fn (g) -> guarded(g, \"acct\")
    return hand(fn (id) -> move_money(id))
"
    ));
    assert!(has_effects_error(&checked), "got {:?}", checked.errors);
}

#[test]
fn a_pure_lambda_still_goes_anywhere() {
    let checked = check(&format!(
        "{MONEY}
@budget($0.10)
@trust(autonomous)
agent guarded(f: (Int) -> Int, x: Int) -> Int:
    return f(x)

type Step:
    run: (Int) -> Int

calc double(n: Int) -> Int:
    return n * 2

agent main() -> Int:
    doubled = [1, 2, 3].map(x -> x * 2)
    step = Step(fn (n) -> n + 1)
    run = step.run
    return guarded(fn (x) -> x * 2, 1) + guarded(double, 2) + run(3) + doubled[0]
"
    ));
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
}

#[test]
fn a_lambda_given_to_a_built_in_method_may_make_calls_where_it_is_written() {
    // `map` calls the lambda here, in `main`, so its calls count toward
    // `main`: the budget sees them.
    let fine = check(&format!(
        "{MONEY}
agent main() -> List<String>:
    return [\"a\", \"b\"].map(id -> describe(id))
"
    ));
    assert!(fine.errors.is_empty(), "got {:?}", fine.errors);

    let over = check(&format!(
        "{MONEY}
@budget($0.10)
agent main() -> List<String>:
    return [\"a\", \"b\"].map(id -> describe(id))
"
    ));
    // Refused: how many times `map` calls it is not known, so no ceiling holds.
    assert!(
        has_effect_violation(&over, "cost")
            || over.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::BudgetUnbounded { .. })),
        "got {:?}",
        over.errors
    );
}

#[test]
fn a_tool_called_as_a_method_is_a_call_that_has_effects() {
    let account = "type Account:
    id: String

extend Account:
    tool settle(account: Account) -> Int dangerous
";
    // In a lambda passed to an autonomous agent.
    let lambda = check(&format!(
        "{account}
@trust(autonomous)
agent guarded(f: (Account) -> Int, account: Account) -> Int:
    return f(account)

agent main() -> Int:
    approve Settle(\"acct\")
    return guarded(fn (a) -> a.settle(), Account(\"acct\"))
"
    ));
    assert!(has_effects_error(&lambda), "got {:?}", lambda.errors);

    // In a `calc`, which must be pure.
    let calc = check(&format!(
        "{account}
calc total(account: Account) -> Int:
    return account.settle()
"
    ));
    assert!(
        calc.errors.iter().any(|e| matches!(&e.kind, TypeErrorKind::FnBodyNotPure { what, .. } if what.contains("`settle` as a method"))),
        "got {:?}",
        calc.errors
    );
}

const GUARDED: &str = "@trust(autonomous)
@budget($0.10)
agent guarded(f: (String) -> Int, id: String) -> Int:
    return f(id)
";

#[test]
fn a_lambda_that_calls_an_agent_that_does_nothing_goes_anywhere() {
    // `count` only computes; calling it does nothing outside the lambda,
    // so the lambda may go to an autonomous, budgeted agent, or a `calc`.
    let checked = check(&format!(
        "{MONEY}
{GUARDED}
agent count(id: String) -> Int:
    return id.length() + 1

agent relay(id: String) -> Int:
    return count(id)

calc twice(f: (String) -> Int, id: String) -> Int:
    return f(id) + f(id)

agent main() -> Int:
    return guarded(fn (id) -> relay(id), \"acct\") + twice(fn (id) -> count(id), \"b\")
"
    ));
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
}

#[test]
fn an_agent_that_does_something_through_another_still_counts() {
    // `relay` calls `drain`, which moves money: a lambda that calls
    // `relay` does that too.
    let through_agent = check(&format!(
        "{MONEY}
{GUARDED}
agent drain(id: String) -> Int:
    approve MoveMoney(id)
    return move_money(id)

agent relay(id: String) -> Int:
    return drain(id)

agent main() -> Int:
    return guarded(fn (id) -> relay(id), \"acct\")
"
    ));
    assert!(has_effects_error(&through_agent), "got {:?}", through_agent.errors);

    // A prompt declared with no `uses` still calls a model, and costs.
    let unpriced = check(&format!(
        "{GUARDED}
prompt shout(id: String) -> Int:
    \"How loud is {{id}}?\"

agent ask_model(id: String) -> Int:
    return shout(id)

agent main() -> Int:
    return guarded(fn (id) -> ask_model(id), \"acct\")
"
    ));
    assert!(has_effects_error(&unpriced), "got {:?}", unpriced.errors);
}

#[test]
fn a_lambda_with_effects_goes_to_an_agent_with_no_limits() {
    // `apply` promises nothing about what it runs, and the lambda's call
    // counts toward `main`, where it is written.
    let checked = check(&format!(
        "{MONEY}
agent apply(f: (String) -> Int, id: String) -> Int:
    return f(id)

agent main() -> Int:
    approve MoveMoney(\"acct\")
    return apply(fn (id) -> move_money(id), \"acct\")
"
    ));
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
}

#[test]
fn an_agent_with_no_limits_cannot_hand_its_function_on_to_one_with_limits() {
    // Directly.
    let direct = check(&format!(
        "{MONEY}
{GUARDED}
agent apply(f: (String) -> Int, id: String) -> Int:
    return guarded(f, id)

agent main() -> Int:
    approve MoveMoney(\"acct\")
    return apply(fn (id) -> move_money(id), \"acct\")
"
    ));
    assert!(has_effects_error(&direct), "got {:?}", direct.errors);

    // Through another agent with no limits.
    let through = check(&format!(
        "{MONEY}
{GUARDED}
agent relay(g: (String) -> Int, id: String) -> Int:
    return guarded(g, id)

agent apply(f: (String) -> Int, id: String) -> Int:
    return relay(f, id)

agent main() -> Int:
    approve MoveMoney(\"acct\")
    return apply(fn (id) -> move_money(id), \"acct\")
"
    ));
    assert!(has_effects_error(&through), "got {:?}", through.errors);

    // Wrapped in a lambda of its own.
    let wrapped = check(&format!(
        "{MONEY}
{GUARDED}
agent apply(f: (String) -> Int, id: String) -> Int:
    return guarded(fn (x) -> f(x), id)

agent main() -> Int:
    return apply(fn (id) -> id.length(), \"acct\")
"
    ));
    assert!(has_effects_error(&wrapped), "got {:?}", wrapped.errors);
}

#[test]
fn an_agent_with_limits_still_takes_only_a_function_that_computes() {
    // Each kind of limit keeps the rule: a constraint, a `uses` row, an
    // action, an exported agent.
    for receiver in [
        "@trust(autonomous)\nagent hold(f: (String) -> Int, id: String) -> Int:\n    return f(id)\n",
        "@deterministic\nagent hold(f: (String) -> Int, id: String) -> Int:\n    return f(id)\n",
        "agent hold(f: (String) -> Int, id: String) -> Int uses pricey_model:\n    return f(id)\n",
        "public agent hold(f: (String) -> Int, id: String) -> Int:\n    return f(id)\n",
    ] {
        let checked = check(&format!(
            "{MONEY}
{receiver}
agent main() -> Int:
    approve MoveMoney(\"acct\")
    return hold(fn (id) -> move_money(id), \"acct\")
"
        ));
        assert!(has_effects_error(&checked), "{receiver}: got {:?}", checked.errors);
    }
}

#[test]
fn a_lambda_that_hands_on_a_function_with_effects_has_them() {
    // `apply` does nothing itself, but the lambda gives it `drain`, which
    // it calls: inside `guarded`.
    let to_agent = check(&format!(
        "{MONEY}
{GUARDED}
agent apply(f: (String) -> Int, id: String) -> Int:
    return f(id)

agent main() -> Int:
    approve MoveMoney(\"acct\")
    drain = fn (id) -> move_money(id)
    return guarded(fn (id) -> apply(drain, id), \"acct\")
"
    ));
    assert!(has_effects_error(&to_agent), "got {:?}", to_agent.errors);

    // To a built-in method, which calls it in the lambda.
    let to_method = check(&format!(
        "{MONEY}
{GUARDED}
agent main() -> Int:
    approve MoveMoney(\"acct\")
    drain = fn (id) -> move_money(id)
    return guarded(fn (id) -> [id].map(drain)[0], \"acct\")
"
    ));
    assert!(has_effects_error(&to_method), "got {:?}", to_method.errors);
}

#[test]
fn a_typed_local_holds_a_lambda_with_effects_in_the_body_that_wrote_it() {
    let called_here = check(&format!(
        "{MONEY}
agent main() -> Int:
    approve MoveMoney(\"acct\")
    drain: (String) -> Int = fn (id) -> move_money(id)
    return drain(\"acct\") + drain(\"other\")
"
    ));
    assert!(called_here.errors.is_empty(), "got {:?}", called_here.errors);

    // Its type now says it does things, so it goes nowhere a written
    // function type promises otherwise.
    let passed_on = check(&format!(
        "{MONEY}
{GUARDED}
agent main() -> Int:
    approve MoveMoney(\"acct\")
    drain: (String) -> Int = fn (id) -> move_money(id)
    return guarded(drain, \"acct\")
"
    ));
    assert!(has_effects_error(&passed_on), "got {:?}", passed_on.errors);

    // A pure lambda kept in a typed local still goes anywhere.
    let pure = check(&format!(
        "{GUARDED}
agent main() -> Int:
    size: (String) -> Int = fn (id) -> id.length()
    return guarded(size, \"acct\")
"
    ));
    assert!(pure.errors.is_empty(), "got {:?}", pure.errors);
}

#[test]
fn the_shapes_main_had_to_change_check_again() {
    // A native parity test's: a lambda that calls an agent, handed to a
    // `calc`. `hello` and `note` only compute.
    let calls_agent = check(
        "agent hello(who: String, mark: String) -> String:
    return \"hi \" + who + mark

calc size(f: (String) -> String) -> Int:
    return f(\"ab\").length() + f(\"c\").length()

agent note(text: String, mark: String) -> Nothing:
    kept = text + mark

calc twice(f: (String) -> Nothing) -> Int:
    f(\"a\")
    f(\"b\")
    return 2

agent main() -> Int:
    mark = \"!\" + \"?\"
    return size(who -> hello(who, mark)) + twice(text -> note(text, mark)) + mark.length()
",
    );
    assert!(calls_agent.errors.is_empty(), "got {:?}", calls_agent.errors);

    // The REPL's: lambdas that call an agent, kept in a list and handed to
    // a `calc`.
    let in_a_list = check(
        "agent greet(name: String) -> String:
    return \"hello \" + name

calc call_at(fs: List<(String) -> String>, i: Int, name: String) -> String:
    return fs[i](name)

agent main() -> String:
    both = [fn (name: String) -> greet(name), fn (name: String) -> greet(name) + \"!\"]
    return call_at(both, 1, \"ada\")
",
    );
    assert!(in_a_list.errors.is_empty(), "got {:?}", in_a_list.errors);
}
