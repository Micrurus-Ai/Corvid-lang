//! Which actions can be undone is the compiler's decision, from the effects
//! everything an action can reach declares (agent activity AA-2): an action
//! that only writes tables can be; one that reaches an irreversible tool
//! cannot, even through a fan-out or a helper agent.

use corvid_driver::compile_to_ir;
use corvid_ir::parallel_profile::agent_undo_profile;

const SRC: &str = r#"effect send_email:
    reversible: false
    trust: autonomous

effect read_rate:
    reversible: true

database ledger:
    engine: sqlite
    location: "ledger.sqlite"

table Expense:
    key id: Int
    note: String

tool email_receipt(note: String) -> String uses send_email

tool exchange_rate(currency: String) -> Int uses read_rate

agent add_expense(id: Int, note: String) -> Result<Expense, Conflict<Expense>>:
    return Expense.insert(Expense(id, note))

agent add_converted(id: Int, note: String) -> Result<Expense, Conflict<Expense>>:
    rate = exchange_rate("EUR")
    return Expense.insert(Expense(id, note + " at " + rate.to_string()))

agent add_and_email(id: Int, note: String) -> String:
    added = Expense.insert(Expense(id, note))
    return email_receipt(note)

agent email_each(notes: List<String>) -> List<String>:
    return parallel for note in notes, at most 2:
        email_receipt(note)

agent through_a_helper(notes: List<String>) -> List<String>:
    return email_each(notes)
"#;

fn reversible(name: &str) -> bool {
    let ir = compile_to_ir(SRC).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    agent_undo_profile(&ir, name).unwrap_or_else(|| panic!("no agent `{name}`")).reversible
}

#[test]
fn an_action_that_only_writes_tables_or_calls_reversible_tools_can_be_undone() {
    assert!(reversible("add_expense"));
    assert!(reversible("add_converted"), "a tool declared reversible keeps it reversible");
}

#[test]
fn an_action_that_reaches_an_irreversible_tool_cannot_be_undone_however_it_reaches_it() {
    assert!(!reversible("add_and_email"), "a direct call");
    assert!(!reversible("email_each"), "inside a fan-out, which the strict walk enters");
    assert!(!reversible("through_a_helper"), "through another agent");
}
