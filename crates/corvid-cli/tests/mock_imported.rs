//! A test file mocks a tool or prompt it imported with `use` (market
//! readiness, item 10). A mock could name only a declaration of its own
//! file: one for an imported tool failed with "cannot call a value of
//! type mock target".

use std::process::Command;

const AI: &str = r#"public tool lookup(id: String) -> String

public prompt summarize(text: String) -> String:
    """Summarize {text}"""

public agent describe(id: String) -> String:
    return summarize(lookup(id))
"#;

fn corvid_test(main: &str) -> (Option<i32>, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("ai.cor"), AI).unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).current_dir(dir.path()).arg("test").arg(&path).output().unwrap();
    (output.status.code(), format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
}

/// The mocks answer a call written in the test file and a call made
/// inside the imported module, tool and prompt alike.
#[test]
fn an_imported_tool_and_prompt_are_mocked_from_the_test_file() {
    let (code, shown) = corvid_test(
        r#"import "./ai" use lookup, summarize, describe

mock lookup(id: String) -> String:
    return "doc " + id

mock summarize(text: String) -> String:
    return "short: " + text

test the_imported_tool_is_mocked:
    assert lookup("7") == "doc 7"

test a_call_inside_the_module_meets_the_mocks:
    assert describe("7") == "short: doc 7"
"#,
    );
    assert_eq!(code, Some(0), "{shown}");
    assert!(shown.contains("2 passed, 0 failed"), "{shown}");
}

/// A mock of an imported tool is held to the tool's signature, and an
/// imported agent is still not something a mock replaces.
#[test]
fn a_mock_of_an_imported_declaration_is_held_to_its_signature() {
    let (code, shown) = corvid_test("import \"./ai\" use lookup\n\nmock lookup(id: Int) -> String:\n    return \"x\"\n\ntest t:\n    assert lookup(\"7\") == \"x\"\n");
    assert_ne!(code, Some(0), "{shown}");
    assert!(shown.contains("mock `lookup` parameter `id`"), "{shown}");

    let (code, shown) = corvid_test("import \"./ai\" use describe\n\nmock describe(id: String) -> String:\n    return \"x\"\n\ntest t:\n    assert describe(\"7\") == \"x\"\n");
    assert_ne!(code, Some(0), "{shown}");
    assert!(shown.contains("a mock cannot replace `describe`: it is an agent imported with `use`"), "{shown}");
}
