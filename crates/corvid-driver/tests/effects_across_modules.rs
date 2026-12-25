//! An agent's effects include those of the tools it calls in other `.cor`
//! modules, through a `use` name or `alias.name`, so its effect
//! constraints hold across a project: an `@trust(autonomous)` agent cannot
//! reach a tool that needs a person by importing it.

use corvid_driver::compile_to_ir_with_config_at_path;
use std::path::Path;

const BILLING: &str = "effect needs_person:\n    trust: human_required\n\npublic tool wire(amount: Int) -> Int uses needs_person\n";

fn errors(dir: &Path, main: &str) -> Vec<String> {
    let path = dir.join("main.cor");
    std::fs::write(&path, main).expect("write main");
    match compile_to_ir_with_config_at_path(main, &path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("billing.cor"), BILLING).expect("write module");
    dir
}

#[test]
fn the_same_tool_declared_here_breaks_the_constraint() {
    let dir = tempfile::tempdir().unwrap();
    let main = format!("{BILLING}\n@trust(autonomous)\nagent bot(amount: Int) -> Int:\n    return wire(amount)\n");
    assert!(errors(dir.path(), &main).iter().any(|m| m.contains("trust")), "the local case is refused");
}

#[test]
fn an_imported_tool_breaks_the_constraint_through_a_use_name() {
    let dir = project();
    let main = "import \"./billing\" use wire\n\n@trust(autonomous)\nagent bot(amount: Int) -> Int:\n    return wire(amount)\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|m| m.contains("trust")), "{found:#?}");
}

#[test]
fn an_imported_tool_breaks_the_constraint_through_an_alias() {
    let dir = project();
    let main = "import \"./billing\" as billing\n\n@trust(autonomous)\nagent bot(amount: Int) -> Int:\n    return billing.wire(amount)\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|m| m.contains("trust")), "{found:#?}");
}

/// An imported agent's body is followed in its module: calling an agent
/// that calls the tool is the same as calling the tool.
#[test]
fn an_imported_agent_that_calls_the_tool_breaks_it_too() {
    let dir = tempfile::tempdir().unwrap();
    let flow = format!("{BILLING}\npublic agent pay(amount: Int) -> Int:\n    return wire(amount)\n");
    std::fs::write(dir.path().join("flow.cor"), flow).unwrap();
    let main = "import \"./flow\" use pay\n\n@trust(autonomous)\nagent bot(amount: Int) -> Int:\n    return pay(amount)\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|m| m.contains("trust")), "{found:#?}");
}

/// A module whose public agent reaches the tool through a method,
/// `account.drain()`, not by name.
const FLOW_WITH_A_METHOD: &str = "effect needs_person:
    trust: human_required

effect costly:
    cost: $0.50

public type Account:
    id: Int

tool wire(amount: Int) -> Int uses needs_person, costly

extend Account:
    agent drain(account: Account) -> Int:
        return wire(account.id)

public agent pay(account: Account) -> Int:
    return account.drain()
";

/// A method called inside an imported module counts toward the caller's
/// trust, as the same call by name does. Before, the module was not
/// type-checked when its calls were followed, so the method was walked
/// past and the agent compiled.
#[test]
fn a_method_called_inside_an_imported_module_breaks_the_trust_constraint() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("flow.cor"), FLOW_WITH_A_METHOD).unwrap();
    let main = "import \"./flow\" use pay, Account\n\n@trust(autonomous)\nagent bot(account: Account) -> Int:\n    return pay(account)\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|m| m.contains("`bot`") && m.contains("trust")), "{found:#?}");
}

/// The same method's cost counts toward the caller's budget.
#[test]
fn a_method_called_inside_an_imported_module_counts_toward_the_budget() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("flow.cor"), FLOW_WITH_A_METHOD).unwrap();
    let main = "import \"./flow\" as flow\n\n@budget($0.10)\nagent bot(account: flow.Account) -> Int:\n    return flow.pay(account)\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|m| m.contains("`bot`") && m.contains("cost")), "{found:#?}");
}

/// A module that imports another is checked knowing what the other's
/// methods reach: the constraint in the middle module holds too.
#[test]
fn a_method_two_modules_away_breaks_a_constraint_in_the_middle_module() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("flow.cor"), FLOW_WITH_A_METHOD).unwrap();
    std::fs::write(
        dir.path().join("desk.cor"),
        "import \"./flow\" use pay, Account\n\n@trust(autonomous)\npublic agent clerk(account: Account) -> Int:\n    return pay(account)\n",
    )
    .unwrap();
    let main = "import \"./desk\" use clerk\nimport \"./flow\" use Account\n\nagent main(account: Account) -> Int:\n    return clerk(account)\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|m| m.contains("`clerk`") && m.contains("trust")), "{found:#?}");
}

/// What an import requires of a module's exported agents is held through
/// the methods they call too. Before, it was checked against a summary
/// made when the module was loaded, which did not follow a method.
#[test]
fn an_import_that_requires_a_trust_level_sees_through_a_method() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("flow.cor"), FLOW_WITH_A_METHOD).unwrap();
    let main = "import \"./flow\" requires @trust(autonomous) as flow\n\nagent main(account: flow.Account) -> Int:\n    return flow.pay(account)\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|m| m.contains("exported agent `pay`") && m.contains("trust")), "{found:#?}");
}

/// A method inside an imported module that does nothing outside itself
/// adds no refusal.
#[test]
fn a_method_inside_an_imported_module_within_the_constraint_compiles() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("names.cor"),
        "public type Account:\n    id: Int\n\nextend Account:\n    agent label(account: Account) -> Int:\n        return account.id\n\npublic agent show(account: Account) -> Int:\n    return account.label()\n",
    )
    .unwrap();
    let main = "import \"./names\" use show, Account\n\n@budget($0.10)\n@trust(autonomous)\nagent bot(account: Account) -> Int:\n    return show(account)\n";
    assert_eq!(errors(dir.path(), main), Vec::<String>::new());
}

/// An imported tool within the constraint still compiles: following
/// imports adds no false refusals.
#[test]
fn an_imported_tool_within_the_constraint_compiles() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("lookup.cor"),
        "effect reads:\n    trust: autonomous\n\npublic tool find(id: Int) -> Int uses reads\n",
    )
    .unwrap();
    let main = "import \"./lookup\" use find\n\n@trust(autonomous)\nagent bot(id: Int) -> Int:\n    return find(id)\n";
    assert_eq!(errors(dir.path(), main), Vec::<String>::new());
}
