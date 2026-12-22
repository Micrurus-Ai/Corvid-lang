//! Compiler questions for coding AIs, CQ-3: what a change does to the
//! application, against a base version read through a function.

use std::path::{Path, PathBuf};

use corvid_driver::change_impact::{impact_of_change, Change, ContractComparison};
use corvid_driver::callers::UseKind;

const BOARD: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours

type Column:
    | Todo
    | Done

type MoveCard:
    card: Int
    to: Column
    position: Int where between(0, 500)

action move_card(move: MoveCard, by: Caller) -> Int requires permission("board.edit"):
    assistants: allow "Move a card to another column."
    return move.position

agent board_controls(card: Int) -> String:
    return form_for(move_card, MoveCard(card, Done, 0), "Move")
"#;

/// The working tree holds `now`; the base holds `BOARD`.
fn impact(now: &str) -> corvid_driver::change_impact::Impact {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.cor");
    std::fs::write(&main, now).unwrap();
    let base = |path: &Path| (path == main.as_path()).then(|| BOARD.to_string());
    let impact = impact_of_change(&main, &[], &base).unwrap();
    drop(dir);
    impact
}

#[test]
fn a_changed_action_input_lists_the_action_and_every_caller_of_it() {
    let now = BOARD.replace(
        "action move_card(move: MoveCard, by: Caller)",
        "action move_card(move: MoveCard, note: String, by: Caller)",
    );
    let impact = impact(&now);
    let action = impact.changed.iter().find(|c| c.declaration == "action move_card").expect("the action is listed");
    assert_eq!(action.change, Change::Changed);
    let uses: Vec<(UseKind, &str)> = action.callers.iter().map(|c| (c.use_kind, c.holder.as_str())).collect();
    assert!(uses.contains(&(UseKind::Form, "agent board_controls")), "{uses:?}");
    assert!(uses.contains(&(UseKind::AssistantExposure, "action move_card")), "{uses:?}");
    // Nothing else changed.
    assert_eq!(impact.changed.len(), 1, "{:#?}", impact.changed);
}

#[test]
fn a_narrower_input_is_a_breaking_contract_change_when_both_compile() {
    let now = BOARD.replace("between(0, 500)", "between(0, 100)");
    let impact = impact(&now);
    assert_eq!(impact.changed.iter().map(|c| c.declaration.as_str()).collect::<Vec<_>>(), ["type MoveCard"]);
    let ContractComparison::Yes { changes } = &impact.contract else {
        panic!("both versions compile, so the contracts are compared: {:?}", impact.contract);
    };
    let change = changes.iter().find(|c| c.action == "move_card").expect("move_card changed for clients");
    assert_eq!(change.severity, corvid_abi::action_changes::ChangeSeverity::Breaking, "{change:?}");
}

#[test]
fn a_change_that_stops_the_program_compiling_still_lists_its_callers() {
    let now = BOARD.replace("type MoveCard:\n    card: Int\n", "type MoveCard:\n    card: Int\n    note: String\n");
    let impact = impact(&now);
    assert!(impact.changed.iter().any(|c| c.declaration == "type MoveCard" && c.change == Change::Changed));
    let ContractComparison::No { reason } = &impact.contract else {
        panic!("the working tree does not compile: {:?}", impact.contract);
    };
    assert!(reason.contains("check()"), "{reason}");
}

#[test]
fn an_added_and_a_removed_declaration_are_named() {
    let now = BOARD.replace("agent board_controls(card: Int) -> String:", "agent card_controls(card: Int) -> String:");
    let impact = impact(&now);
    let named: Vec<(&str, Change)> = impact.changed.iter().map(|c| (c.declaration.as_str(), c.change)).collect();
    assert!(named.contains(&("agent card_controls", Change::Added)), "{named:?}");
    assert!(named.contains(&("agent board_controls", Change::Removed)), "{named:?}");
}

/// A file of the program's that changed is compared too, and its base
/// text is read from the base.
#[test]
fn a_changed_module_is_compared_from_its_own_base() {
    let dir = tempfile::tempdir().unwrap();
    let math = dir.path().join("math.cor");
    let main = dir.path().join("main.cor");
    let main_source = "import \"./math\" use double\n\nagent main() -> Int:\n    return double(3)\n";
    std::fs::write(&math, "public agent double(n: Int) -> Int:\n    return n * 3\n").unwrap();
    std::fs::write(&main, main_source).unwrap();
    let base = |path: &Path| match path.file_name().and_then(|n| n.to_str()) {
        Some("math.cor") => Some("public agent double(n: Int) -> Int:\n    return n * 2\n".to_string()),
        Some("main.cor") => Some(main_source.to_string()),
        _ => None,
    };
    let impact = impact_of_change(&main, &[PathBuf::from(&math)], &base).unwrap();
    let double = impact.changed.iter().find(|c| c.declaration == "agent double").expect("the module's agent changed");
    assert!(double.callers.iter().any(|c| c.holder == "agent main"), "{:#?}", double.callers);
}

/// A change to a tool a test file mocks names the mock, reached through
/// the module's alias; a change to the mock itself is named too.
#[test]
fn a_changed_tool_names_the_test_file_that_mocks_it() {
    let dir = tempfile::tempdir().unwrap();
    let ai = dir.path().join("ai.cor");
    let main = dir.path().join("main.cor");
    let ai_before = "public tool lookup(id: String) -> String\n\npublic agent describe(id: String) -> String:\n    return lookup(id)\n";
    let main_before = "import \"./ai\" as ai\n\nmock ai.lookup(id: String) -> String:\n    return \"doc \" + id\n\ntest t:\n    assert ai.describe(\"7\") == \"doc 7\"\n";
    std::fs::write(&ai, ai_before.replace("lookup(id: String) -> String\n", "lookup(id: Int) -> String\n")).unwrap();
    std::fs::write(&main, main_before.replace("\"doc \"", "\"page \"")).unwrap();
    let base = |path: &Path| match path.file_name().and_then(|n| n.to_str()) {
        Some("ai.cor") => Some(ai_before.to_string()),
        Some("main.cor") => Some(main_before.to_string()),
        _ => None,
    };
    let impact = impact_of_change(&main, &[PathBuf::from(&ai)], &base).unwrap();
    let tool = impact.changed.iter().find(|c| c.declaration == "tool lookup").expect("the tool changed");
    let mock = tool.callers.iter().find(|c| c.use_kind == UseKind::Mock).unwrap_or_else(|| panic!("{:#?}", tool.callers));
    assert_eq!((mock.holder.as_str(), mock.file.file_name().unwrap().to_str().unwrap(), mock.line), ("mock ai.lookup", "main.cor", 3));
    let changed_mock = impact.changed.iter().find(|c| c.declaration == "mock ai.lookup").expect("the mock changed");
    assert_eq!(changed_mock.change, Change::Changed);
    assert!(changed_mock.callers.iter().any(|c| c.holder == "agent describe"), "{:#?}", changed_mock.callers);
}
