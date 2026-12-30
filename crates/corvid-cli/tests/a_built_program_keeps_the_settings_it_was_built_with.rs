//! A built program keeps the settings it was built with. Every build of a
//! project puts its `corvid.toml` beside what it makes in `target/bin/`,
//! so a program built earlier once read the prices a later build left
//! there, and could pass its `@budget` with them. Now it refuses to start,
//! naming the file, unless the operator names a settings file with
//! `CORVID_CONFIG`, which is taken as it is. The server built after it
//! starts with its own.

mod serve_support;

use std::path::Path;
use std::process::{Command, Output, Stdio};

const PROGRAM: &str = r#"prompt answer(q: String) -> String:
    "Answer {q}."

@budget($0.50)
agent main() -> String:
    first = answer("one")
    second = answer("two")
    return second

traces: none

server desk:
    timeout: 30s

    route GET "/n" -> json Int:
        return 7
"#;

/// The model priced at `dollars` a million tokens each way.
fn settings(dollars: u32) -> String {
    format!("[llm.models.priced]\ncapability = \"basic\"\ninput_cost_per_million = {dollars}\noutput_cost_per_million = {dollars}\n")
}

/// The program built plainly, run with a stand-in model whose calls each
/// use a thousand tokens each way: $0.30 a call at $150 a million.
fn run(dir: &Path, config: Option<&Path>) -> Output {
    let mut command = Command::new(dir.join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" }));
    command
        .current_dir(dir)
        .stdin(Stdio::null())
        .env_remove("CORVID_CONFIG")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "an answer")
        .env("CORVID_MODEL", "priced")
        .env("CORVID_TEST_MOCK_LLM_TOKENS", "1000,1000");
    if let Some(config) = config {
        command.env("CORVID_CONFIG", config);
    }
    command.output().unwrap()
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[test]
fn a_program_built_before_another_build_refuses_its_prices() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("main.cor"), PROGRAM).unwrap();
    std::fs::write(root.join("corvid.toml"), settings(150)).unwrap();
    let built = corvid_test_paths::corvid_build_for_tests(env!("CARGO_BIN_EXE_corvid")).arg("main.cor").current_dir(root).output().unwrap();
    assert!(built.status.success(), "build: {}", said(&built));
    let budget = corvid_runtime::budget::budget_exceeded_message(0.50, 0.60);

    // As built, the second call passes the budget.
    let as_built = run(root, None);
    assert!(!as_built.status.success() && said(&as_built).contains(&budget), "{}", said(&as_built));

    // The prices drop, and the server is built into the same folder.
    let kept = root.join("kept.toml");
    std::fs::copy(root.join("corvid.toml"), &kept).unwrap();
    std::fs::write(root.join("corvid.toml"), settings(1)).unwrap();
    let mut server = serve_support::built_server(root);

    // The program built first refuses the file the server's build left,
    // where it once ran to the end at the new price.
    let after = run(root, None);
    assert!(!after.status.success(), "the program ran with another build's prices: {}", said(&after));
    let refusal = said(&after);
    assert!(refusal.contains("is not the `corvid.toml` this program was built with"), "{refusal}");
    assert!(refusal.contains("another build of this project put its own there"), "{refusal}");
    assert!(refusal.contains("build it again"), "{refusal}");
    assert!(refusal.contains("CORVID_CONFIG"), "{refusal}");
    assert!(!refusal.contains("an answer"), "{refusal}");

    // A file the operator names is theirs, and taken as it is.
    let named = run(root, Some(&kept));
    assert!(!named.status.success() && said(&named).contains(&budget), "{}", said(&named));

    // The server starts with the settings it was built with.
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut server);
    let answered = serve_support::request_as(port, "GET", "/n", "application/json", "", &[]);
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(answered.map(|(status, _, body)| (status, body)), Some((200, serde_json::json!(7))));
}

/// The other order: a server built first, the settings changed, and
/// another build of the project made afterwards. The server refuses to
/// start, though nobody touched what its build made, and its sentence says
/// another build may have replaced the file and that building it again
/// fixes it.
#[test]
fn a_server_built_before_another_build_says_why_its_settings_changed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("main.cor"), PROGRAM).unwrap();
    std::fs::write(root.join("corvid.toml"), settings(150)).unwrap();
    let mut server = serve_support::built_server(root);

    std::fs::write(root.join("corvid.toml"), settings(1)).unwrap();
    let built = corvid_test_paths::corvid_build_for_tests(env!("CARGO_BIN_EXE_corvid")).arg("main.cor").current_dir(root).output().unwrap();
    assert!(built.status.success(), "build: {}", said(&built));

    let started = server.env_remove("CORVID_CONFIG").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let ended = started.wait_with_output().unwrap();
    let refusal = said(&ended);
    assert!(!ended.status.success(), "the server started with another build's settings: {refusal}");
    assert!(refusal.contains("is not the `corvid.toml` this program was built with"), "{refusal}");
    assert!(refusal.contains("another build of this project put its own there"), "{refusal}");
    assert!(refusal.contains("build it again"), "{refusal}");
    assert!(!refusal.contains("listening"), "{refusal}");
}
