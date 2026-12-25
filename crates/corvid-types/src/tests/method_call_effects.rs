//! A tool, prompt or agent called as a method (`account.drain()`) gives its
//! caller what it does, exactly as the same declaration called by name
//! does: its effects count toward `@trust`, its cost toward `@budget`, and
//! a dangerous call it makes without an approval is found from a route.
//! Before, the effect analysis followed only calls by name, so a method
//! walked past every one of those checks.

use super::{check, has_effect_violation};
use crate::errors::TypeErrorKind;

const EFFECTS: &str = "effect transfer_money:
    cost: $0.50
    trust: human_required

type Account:
    id: String

tool move_money(id: String) -> Nothing dangerous uses transfer_money
";

#[test]
fn an_agent_called_as_a_method_counts_toward_the_callers_trust() {
    // The same agent, called by name, is refused: the control.
    let by_name = check(&format!(
        "{EFFECTS}
agent drain(account: Account) -> Nothing:
    approve MoveMoney(account.id)
    return move_money(account.id)

@trust(autonomous)
agent outer(account: Account) -> Nothing:
    return drain(account)
"
    ));
    assert!(has_effect_violation(&by_name, "trust"), "got: {:?}", by_name.errors);

    let as_method = check(&format!(
        "{EFFECTS}
extend Account:
    agent drain(account: Account) -> Nothing:
        approve MoveMoney(account.id)
        return move_money(account.id)

@trust(autonomous)
agent outer(account: Account) -> Nothing:
    return account.drain()
"
    ));
    assert!(has_effect_violation(&as_method, "trust"), "got: {:?}", as_method.errors);
}

#[test]
fn an_agent_called_as_a_method_counts_toward_the_callers_budget() {
    let as_method = check(&format!(
        "{EFFECTS}
extend Account:
    agent drain(account: Account) -> Nothing:
        approve MoveMoney(account.id)
        return move_money(account.id)

@budget($0.10)
agent outer(account: Account) -> Nothing:
    return account.drain()
"
    ));
    // The path names the step the method takes that costs.
    assert!(
        as_method.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::EffectConstraintViolation { message, .. }
                if message.contains("path: move_money")
        )),
        "got: {:?}",
        as_method.errors
    );
}

#[test]
fn a_tool_called_as_a_method_counts_toward_trust_and_budget() {
    let as_method = check(&format!(
        "{EFFECTS}
extend Account:
    tool settle(account: Account) -> Nothing uses transfer_money

@budget($0.10)
@trust(autonomous)
agent outer(account: Account) -> Nothing:
    return account.settle()
"
    ));
    assert!(has_effect_violation(&as_method, "trust"), "got: {:?}", as_method.errors);
    assert!(has_effect_violation(&as_method, "cost"), "got: {:?}", as_method.errors);
}

#[test]
fn a_prompt_called_as_a_method_counts_toward_the_callers_budget() {
    let as_method = check(
        "effect pricey_model:
    cost: $0.40

type Account:
    id: String

extend Account:
    prompt describe(account: Account) -> String uses pricey_model:
        \"Describe {account.id}.\"

@budget($0.10)
agent outer(account: Account) -> String:
    return account.describe()
",
    );
    assert!(has_effect_violation(&as_method, "cost"), "got: {:?}", as_method.errors);
}

#[test]
fn a_method_called_through_another_method_still_counts() {
    let nested = check(&format!(
        "{EFFECTS}
extend Account:
    agent drain(account: Account) -> Nothing:
        approve MoveMoney(account.id)
        return move_money(account.id)
    agent close(account: Account) -> Nothing:
        return account.drain()

@trust(autonomous)
agent outer(account: Account) -> Nothing:
    return account.close()
"
    ));
    assert!(has_effect_violation(&nested, "trust"), "got: {:?}", nested.errors);
}

#[test]
fn a_method_with_nothing_costly_leaves_the_caller_within_its_limits() {
    let fine = check(&format!(
        "{EFFECTS}
extend Account:
    agent label(account: Account) -> String:
        return account.id

@budget($0.10)
@trust(autonomous)
agent outer(account: Account) -> String:
    return account.label()
"
    ));
    assert!(fine.errors.is_empty(), "got: {:?}", fine.errors);
}

#[test]
fn two_types_with_a_method_of_the_same_name_are_told_apart() {
    // `Note.close()` costs nothing; `Account.close()` moves money. A caller
    // of the first is not charged for the second.
    let fine = check(&format!(
        "{EFFECTS}
type Note:
    text: String

extend Account:
    agent close(account: Account) -> Nothing:
        approve MoveMoney(account.id)
        return move_money(account.id)

extend Note:
    agent close(note: Note) -> String:
        return note.text

@budget($0.10)
@trust(autonomous)
agent outer(note: Note) -> String:
    return note.close()
"
    ));
    assert!(fine.errors.is_empty(), "got: {:?}", fine.errors);
}

#[test]
fn a_route_that_reaches_a_dangerous_tool_through_a_method_is_named() {
    let route = check(
        r#"
type Receipt:
    id: String

tool issue_refund(id: String) -> Receipt dangerous

type Order:
    id: String

extend Order:
    agent refund(order: Order) -> Receipt:
        return issue_refund(order.id)

traces: none

server refund_api:
    route POST "/refunds" body Order -> json Receipt:
        return body.refund()
"#,
    );
    assert!(
        route.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::ApprovalReachabilityViolation { entrypoint, tool, .. }
                if entrypoint.contains("route POST /refunds") && tool == "issue_refund"
        )),
        "got {:?}",
        route.errors
    );
}

#[test]
fn a_budget_that_reaches_an_unpriced_model_through_a_prompt_method_does_not_compile() {
    let checked = check(
        "model fast:
    provider: openai
    name: \"gpt-4o-mini\"

type Question:
    text: String

extend Question:
    prompt answer(q: Question) -> String:
        route:
            true -> fast
        \"Answer {q.text}\"

@budget($0.50)
agent main(q: Question) -> String:
    return q.answer()
",
    );
    assert!(
        checked.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::BudgetModelUnpriced { agent, prompt, model }
                if agent == "main" && prompt == "answer" && model == "fast"
        )),
        "got {:?}",
        checked.errors
    );
}

#[test]
fn an_action_that_asks_a_person_through_a_method_is_refused() {
    let checked = check(
        "type Ticket:
    text: String

extend Ticket:
    agent pick_team(ticket: Ticket) -> String:
        return choose([\"north\", \"south\"])

action sort_ticket(text: String) -> String requires anyone:
    return Ticket(text).pick_team()
",
    );
    let messages: Vec<String> = checked
        .errors
        .iter()
        .filter(|e| matches!(e.kind, TypeErrorKind::PersonQuestionWithNoOneToAnswer { .. }))
        .map(|e| e.kind.message())
        .collect();
    assert_eq!(messages.len(), 1, "got {:?}", checked.errors);
    assert!(messages[0].contains("(`sort_ticket` → `Ticket.pick_team` → `choose`)"), "{messages:?}");
}

/// A method called inside an imported module counts too, when the caller
/// hands the checker a module graph whose modules nobody has checked yet
/// (the playground and the ABI verifier do): the checker checks each one
/// itself before following a call into it.
#[test]
fn a_method_called_inside_an_imported_module_counts_toward_the_callers_trust() {
    let flow = "effect needs_person:
    trust: human_required

public type Account:
    id: String

tool wire(id: String) -> Nothing uses needs_person

extend Account:
    agent drain(account: Account) -> Nothing:
        return wire(account.id)

public agent pay(account: Account) -> Nothing:
    return account.drain()
";
    let modules = super::module_resolution_from_source(
        "./flow",
        "flow",
        flow,
        corvid_resolve::ModuleSemanticSummary::default(),
        &[("pay", "pay")],
    );
    let checked = super::check_with_modules(
        "import \"./flow\" use pay
import \"./flow\" as flow

@trust(autonomous)
agent bot(account: flow.Account) -> Nothing:
    return pay(account)
",
        &modules,
    );
    assert!(has_effect_violation(&checked, "trust"), "got: {:?}", checked.errors);
}
