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

const AI: &str = "public tool lookup(id: String) -> String\n\npublic calc wrap(text: String) -> String:\n    return \"doc \" + text\n\npublic agent describe(id: String) -> String:\n    return lookup(id)\n";

/// A test file's `mock` of a tool is a use of the tool, in both
/// spellings, and what the mock's body or a fixture calls is found there.
#[test]
fn a_mock_is_found_in_both_spellings_and_its_body_is_searched() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "ai.cor", AI);
    let whole = "import \"./ai\" as ai\n\nmock ai.lookup(id: String) -> String:\n    return ai.wrap(id)\n\ntest t:\n    assert ai.describe(\"7\") == \"doc 7\"\n";
    let whole_path = write(dir.path(), "whole.cor", whole);
    let named = "import \"./ai\" use lookup, wrap\n\nfixture greeting() -> String:\n    return wrap(\"hi\")\n\nmock lookup(id: String) -> String:\n    return id\n\ntest t:\n    assert lookup(\"7\") == \"7\"\n";
    let named_path = write(dir.path(), "named.cor", named);

    let found = |source: &str, path: &std::path::Path, name: &str| -> Vec<(String, UseKind, String, usize)> {
        callers_of(source, path, name)
            .unwrap()
            .iter()
            .map(|c| (c.file.file_name().unwrap().to_string_lossy().to_string(), c.use_kind, c.holder.clone(), c.line))
            .collect()
    };
    let through_alias = found(whole, &whole_path, "lookup");
    assert!(through_alias.contains(&("whole.cor".into(), UseKind::Mock, "mock ai.lookup".into(), 3)), "{through_alias:#?}");
    assert!(through_alias.contains(&("ai.cor".into(), UseKind::Call, "agent describe".into(), 7)), "{through_alias:#?}");
    let in_the_mock = found(whole, &whole_path, "wrap");
    assert!(in_the_mock.contains(&("whole.cor".into(), UseKind::Call, "mock ai.lookup".into(), 4)), "{in_the_mock:#?}");

    let through_use = found(named, &named_path, "lookup");
    assert!(through_use.contains(&("named.cor".into(), UseKind::Mock, "mock lookup".into(), 6)), "{through_use:#?}");
    let in_the_fixture = found(named, &named_path, "wrap");
    assert!(in_the_fixture.contains(&("named.cor".into(), UseKind::Call, "fixture greeting".into(), 4)), "{in_the_fixture:#?}");

    // In one file: the mock replaces the tool declared beside it.
    let local = "tool lookup(id: String) -> String\n\nmock lookup(id: String) -> String:\n    return id\n\ntest t:\n    assert lookup(\"7\") == \"7\"\n";
    let local_path = write(dir.path(), "local.cor", local);
    let here = found(local, &local_path, "lookup");
    assert!(here.contains(&("local.cor".into(), UseKind::Mock, "mock lookup".into(), 3)), "{here:#?}");
    assert!(here.contains(&("local.cor".into(), UseKind::Call, "test t".into(), 7)), "{here:#?}");
}

#[test]
fn an_unknown_name_is_refused_with_near_matches() {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), "main.cor", BOARD);
    let error = callers_of(BOARD, &main, "move").unwrap_err();
    assert!(error.contains("no declaration named `move`") && error.contains("`move_card`"), "{error}");
}
