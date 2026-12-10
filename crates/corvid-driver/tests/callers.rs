//! Compiler questions for coding AIs, CQ-2: every use of a declaration,
//! in every tier and module.

use corvid_driver::callers::{callers_of, UseKind};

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

action archive_card(card: Int, by: Caller) -> Int requires permission("board.edit"):
    return card

agent board_controls(card: Int) -> String:
    move = form_for(move_card, MoveCard(card, Done, 0), "Move")
    archive = button_for(archive_card, card, "Archive")
    return move + archive

agent new_move() -> String:
    return form_for(move_card, "Move a card")
"#;

fn write(dir: &std::path::Path, name: &str, source: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, source).unwrap();
    path
}

#[test]
fn an_action_is_found_in_its_form_and_its_assistant_exposure() {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), "main.cor", BOARD);
    let callers = callers_of(BOARD, &main, "move_card").unwrap();
    let uses: Vec<(UseKind, &str)> = callers.iter().map(|c| (c.use_kind, c.holder.as_str())).collect();
    assert!(uses.contains(&(UseKind::Form, "agent board_controls")), "{callers:#?}");
    assert!(uses.contains(&(UseKind::AssistantExposure, "action move_card")), "{callers:#?}");
    let form = callers.iter().find(|c| c.use_kind == UseKind::Form).unwrap();
    assert_eq!(form.line, 27, "{form:?}");
    // A blank form, with no values, is a use of the action all the same.
    assert!(uses.contains(&(UseKind::Form, "agent new_move")), "{callers:#?}");

    let archive = callers_of(BOARD, &main, "archive_card").unwrap();
    assert_eq!(archive.iter().map(|c| c.use_kind).collect::<Vec<_>>(), [UseKind::Button], "{archive:#?}");
}

/// A use in another module is found through its imports, by alias and by
/// `use`, and each answer names its own file.
#[test]
fn a_call_from_another_module_is_found_through_its_imports() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "math.cor", "public agent double(n: Int) -> Int:\n    return n * 2\n");
    write(dir.path(), "report.cor", "import \"./math\" use double\n\npublic agent four() -> Int:\n    return double(2)\n");
    let main_source = "import \"./math\" as math\nimport \"./report\" as report\n\nagent main() -> Int:\n    return math.double(3) + report.four()\n\ntest doubles:\n    assert math.double(1) == 2\n";
    let main = write(dir.path(), "main.cor", main_source);

    let callers = callers_of(main_source, &main, "double").unwrap();
    let found: Vec<(String, UseKind, String)> = callers
        .iter()
        .map(|c| (c.file.file_name().unwrap().to_string_lossy().to_string(), c.use_kind, c.holder.clone()))
        .collect();
    assert!(found.contains(&("main.cor".into(), UseKind::Call, "agent main".into())), "{found:#?}");
    assert!(found.contains(&("main.cor".into(), UseKind::Call, "test doubles".into())), "{found:#?}");
    assert!(found.contains(&("report.cor".into(), UseKind::Call, "agent four".into())), "{found:#?}");
}

#[test]
fn an_unknown_name_is_refused_with_near_matches() {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), "main.cor", BOARD);
    let error = callers_of(BOARD, &main, "move").unwrap_err();
    assert!(error.contains("no declaration named `move`") && error.contains("`move_card`"), "{error}");
}
