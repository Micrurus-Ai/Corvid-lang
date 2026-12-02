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
