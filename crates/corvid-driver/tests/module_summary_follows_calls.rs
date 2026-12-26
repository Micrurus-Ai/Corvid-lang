//! A module's semantic summary (what `corvid import-summary` and
//! `corvid audit` show, and what `corvid package publish` signs into a
//! registry index) says what each exported agent really reaches: through a
//! call written as a method and through a call into a module it imports.
//!
//! Before, the summary was made when the module was loaded, before it was
//! checked, so it followed neither. A package whose agent wired money
//! through `account.drain()` was published as doing nothing.

use corvid_driver::{
    inspect_import_semantics, publish_package, render_import_semantic_summaries, summarize_module_file,
    PublishPackageOptions,
};
use corvid_ast::DimensionValue;
use corvid_resolve::{AgentSemanticSummary, ModuleSemanticSummary};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;

/// A module whose public agent reaches a costed tool that needs a person
/// through a method, `account.drain()`, never by name.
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

/// A module whose public agent reaches the same tool by name.
const FLOW_BY_NAME: &str = "effect needs_person:
    trust: human_required

effect costly:
    cost: $0.50

tool wire(amount: Int) -> Int uses needs_person, costly

public agent pay(amount: Int) -> Int:
    return wire(amount)
";

/// A module whose public agent does nothing itself but call `pay` in a
/// module it imports.
const DESK: &str = "import \"./flow\" as flow

public agent clerk(amount: Int) -> Int:
    return flow.pay(amount)
";

const SEED: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn assert_reaches_the_tool(agent: Option<&AgentSemanticSummary>, context: &str) {
    let agent = agent.unwrap_or_else(|| panic!("{context}: the agent has no summary"));
    assert!(agent.approval_required, "{context}: the agent needs a person: {agent:#?}");
    let cost = match &agent.cost {
        // Read back from an index, the amount may keep fewer places.
        Some(DimensionValue::Cost(cost)) => cost.to_string().trim_end_matches('0').to_string(),
        other => format!("{other:?}"),
    };
    assert_eq!(cost, "0.5", "{context}: the agent costs $0.50: {agent:#?}");
}

fn published_summary(index: &Path, name: &str) -> ModuleSemanticSummary {
    let index: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(index).unwrap()).unwrap();
    serde_json::from_value(index["packages"][name]["versions"]["1.0.0"]["semantic_summary"].clone())
        .expect("the index carries the package's summary")
}

fn publish(source: &Path, out_dir: &Path) -> ModuleSemanticSummary {
    let published = publish_package(PublishPackageOptions {
        source,
        name: "@scope/flow",
        version: "1.0.0",
        out_dir,
        url_base: "https://packages.example.test",
        signing_seed_hex: SEED,
        key_id: "test-key",
    })
    .expect("publish");
    published_summary(&published.index, "@scope/flow")
}

#[test]
fn import_inspection_follows_a_method_called_inside_the_module() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("flow.cor"), FLOW_WITH_A_METHOD).unwrap();
    let main = dir.path().join("main.cor");
    std::fs::write(&main, "import \"./flow\" as flow\n\nagent main() -> Int:\n    return 1\n").unwrap();

    let summaries = inspect_import_semantics(&main).expect("import summary");
    assert_reaches_the_tool(summaries[0].summary.agents.get("pay"), "import-summary");
    let rendered = render_import_semantic_summaries(&summaries);
    let pay = rendered.lines().find(|line| line.contains("pay (Agent)")).expect("pay is listed");
    assert!(pay.contains("approval_required") && pay.contains("cost=$0.5"), "{rendered}");
}

#[test]
fn the_audit_summary_of_a_file_follows_its_methods() {
    let dir = tempfile::tempdir().unwrap();
    let flow = dir.path().join("flow.cor");
    std::fs::write(&flow, FLOW_WITH_A_METHOD).unwrap();
    let summary = summarize_module_file(&flow).expect("summary");
    assert_reaches_the_tool(summary.agents.get("pay"), "audit");
}

#[test]
fn a_published_package_names_what_its_method_reaches() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("flow.cor");
    std::fs::write(&source, FLOW_WITH_A_METHOD).unwrap();
    let summary = publish(&source, &dir.path().join("registry"));
    assert_reaches_the_tool(summary.agents.get("pay"), "published");
    assert!(summary.exports["pay"].approval_required, "{summary:#?}");
}

#[test]
fn import_inspection_follows_a_call_into_a_further_import() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("flow.cor"), FLOW_BY_NAME).unwrap();
    std::fs::write(dir.path().join("desk.cor"), DESK).unwrap();
    let main = dir.path().join("main.cor");
    std::fs::write(&main, "import \"./desk\" as desk\n\nagent main() -> Int:\n    return 1\n").unwrap();

    let summaries = inspect_import_semantics(&main).expect("import summary");
    assert_reaches_the_tool(summaries[0].summary.agents.get("clerk"), "import-summary");
    assert!(summaries[0].summary.exports["clerk"].approval_required);
}

/// A package that imports a pinned remote module: its agent is published
/// as reaching what the module's agent reaches. (A package's own second
/// file is followed too: `package_summary_follows_its_own_files.rs`.)
#[test]
fn a_published_package_names_what_an_agent_in_a_further_import_reaches() {
    let flow_url = serve("/flow.cor", FLOW_BY_NAME, 1);
    let digest = sha256_hex(FLOW_BY_NAME.as_bytes());
    let desk = format!(
        "import \"{flow_url}\" hash:sha256:{digest} as flow\n\npublic agent clerk(amount: Int) -> Int:\n    return flow.pay(amount)\n"
    );
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("desk.cor");
    std::fs::write(&source, desk).unwrap();
    let summary = publish(&source, &dir.path().join("registry"));
    assert_reaches_the_tool(summary.agents.get("clerk"), "published");
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    corvid_hex::encode(&Sha256::digest(bytes))
}

/// Serve `body` at `path` on a local port for `requests` requests.
fn serve(path: &'static str, body: &'static str, requests: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for _ in 0..requests {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let mut request = [0u8; 1024];
            let n = stream.read(&mut request).unwrap_or(0);
            let found = String::from_utf8_lossy(&request[..n]).starts_with(&format!("GET {path} "));
            let (status, body) = if found { ("200 OK", body) } else { ("404 Not Found", "not found") };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    format!("http://{addr}{path}")
}
