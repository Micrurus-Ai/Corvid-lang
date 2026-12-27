//! A company's own model gateway and its own MCP server, each signed by the
//! company's certificate authority, are trusted when `corvid.toml` names
//! that authority (`[http] trust`) and refused when it does not, alike on
//! the interpreter and as a built program. Before, only connectors trusted
//! the declared authority: a model provider and an MCP server over HTTP
//! each made their own client, and the call was refused either way.
//!
//! The model is an OpenAI-compatible server at
//! `https://models.internal.example/v1`; the MCP server answers JSON-RPC at
//! `https://mcp.internal.example/rpc`. Both are the test's loopback server
//! reached under those public names (see `company_authority`).

mod company_authority;

use company_authority::{make_authority, said, sentence_from, with_network, Seen, Server};
use std::path::Path;
use std::process::{Command, Output};

const MODEL_HOST: &str = "models.internal.example";
const MCP_HOST: &str = "mcp.internal.example";
const MODEL: &str = "openai-compat:https://models.internal.example/v1:company-model";

const ASKS_THE_MODEL: &str = r#"
effect model_call:
    reversible: true

prompt answer(question: String) -> String uses model_call:
    system: "Answer in one word."
    user: "{question}"

agent main() -> String:
    return answer("ping")
"#;

const CALLS_THE_MCP_SERVER: &str = r#"
import "std:mcp" use mcp_call

agent main() -> String:
    return match mcp_call("company", "lookup", "{\"sku\": \"bolt-7\"}"):
        Ok(text) -> text
        Err(why) -> "refused: " + why
"#;

const MCP_SERVER: &str = "\n[mcp.servers.company]\nurl = \"https://mcp.internal.example/rpc\"\ntrust = \"autonomous\"\n";
const TRUSTING: &str = "[http]\ntrust = [\"certs/company-ca.pem\"]\n";
const NOT_TRUSTING: &str = "";

/// The company's servers: the model gateway answers a chat completion,
/// whole or streamed as asked; the MCP server answers a tool call.
fn company_servers(line: &str, body: &str) -> (&'static str, String) {
    if line.starts_with("POST /rpc ") {
        let request: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
        let reply = serde_json::json!({
            "jsonrpc": "2.0",
            "id": request["id"],
            "result": {"content": [{"type": "text", "text": "bolt-7: 42 in stock"}], "isError": false},
        });
        return ("application/json", reply.to_string());
    }
    assert!(line.starts_with("POST /v1/chat/completions "), "the model is asked at its address: {line}");
    let request: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    assert_eq!(request["model"], "company-model", "{body}");
    if request["stream"] == serde_json::json!(true) {
        let event = serde_json::json!({"choices": [{"delta": {"content": "pong"}}]});
        return ("text/event-stream", format!("data: {event}\n\ndata: [DONE]\n\n"));
    }
    let reply = serde_json::json!({"choices": [{"message": {"role": "assistant", "content": "pong"}}]});
    ("application/json", reply.to_string())
}

/// A project holding `program`, `corvid.toml` and the authority's file.
fn project(program: &str, manifest: &str, authority_pem: &str) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src/main.cor"), program).unwrap();
    std::fs::write(project.path().join("corvid.toml"), manifest).unwrap();
    std::fs::create_dir_all(project.path().join("certs")).unwrap();
    std::fs::write(project.path().join("certs/company-ca.pem"), authority_pem).unwrap();
    project
}

/// `corvid run` of the project's program on `target`, asking the company's
/// model.
fn run(project: &Path, target: &str, proxy: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .current_dir(project)
        .args(["run", "src/main.cor", "--target", target])
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
        .env("CORVID_MODEL", MODEL)
        .env("OPENAI_COMPAT_API_KEY", "")
        .env("CORVID_TEST_MOCK_LLM", "0")
        .env_remove("CORVID_ANSWERS");
    with_network(&mut command, proxy);
    command.output().unwrap()
}

/// The program run on the interpreter, then as a built program, against
/// one server; what each said and what the server saw for each.
fn on_both_engines(project: &Path, server: &Server) -> [(&'static str, Output, Vec<Seen>); 2] {
    corvid_test_paths::linked_test_tools_staticlib();
    server.take();
    let interpreted = run(project, "interpreter", &server.proxy);
    let seen_by_interpreter = server.take();
    let built = run(project, "native", &server.proxy);
    let seen_by_built = server.take();
    assert!(!said(&built).contains("running via interpreter"), "the program ran natively: {}", said(&built));
    [("interpreter", interpreted, seen_by_interpreter), ("built program", built, seen_by_built)]
}

#[test]
fn a_company_model_gateway_is_trusted_when_its_authority_is_declared() {
    let authority = make_authority("Company Authority", &[MODEL_HOST, MCP_HOST]);
    let server = Server::start(&authority, company_servers);
    let project = project(ASKS_THE_MODEL, TRUSTING, &authority.pem);
    for (engine, output, seen) in on_both_engines(project.path(), &server) {
        assert!(output.status.success(), "{engine}: {}", said(&output));
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "pong", "{engine}: {}", said(&output));
        assert_eq!(seen, [Seen::Request("POST /v1/chat/completions HTTP/1.1".to_string())], "{engine}");
    }
}

#[test]
fn a_company_model_gateway_is_refused_when_its_authority_is_not_declared() {
    let authority = make_authority("Company Authority", &[MODEL_HOST, MCP_HOST]);
    let server = Server::start(&authority, company_servers);
    let project = project(ASKS_THE_MODEL, NOT_TRUSTING, &authority.pem);
    let mut sentences = Vec::new();
    for (engine, output, seen) in on_both_engines(project.path(), &server) {
        let said = said(&output);
        assert!(!output.status.success(), "{engine}: {said}");
        let sentence = sentence_from(&said, "POST `https://models.internal.example/v1/chat/completions` was not sent")
            .unwrap_or_else(|| panic!("{engine} says the request was not sent and why: {said}"))
            .to_string();
        assert!(sentence.contains("no trusted certificate authority signed"), "{engine}: {sentence}");
        assert!(sentence.contains("trust = [\"certs/company-ca.pem\"]"), "{engine} gives the line that trusts it: {sentence}");
        assert!(!seen.is_empty() && seen.iter().all(|seen| *seen == Seen::HandshakeRefused), "{engine}: no request crossed: {seen:?}");
        sentences.push(sentence);
    }
    assert_eq!(sentences[0], sentences[1], "both engines say the same sentence");
}

#[test]
fn a_company_mcp_server_is_trusted_only_when_its_authority_is_declared() {
    let authority = make_authority("Company Authority", &[MODEL_HOST, MCP_HOST]);
    let server = Server::start(&authority, company_servers);

    let trusting = project(CALLS_THE_MCP_SERVER, &format!("{TRUSTING}{MCP_SERVER}"), &authority.pem);
    for (engine, output, seen) in on_both_engines(trusting.path(), &server) {
        assert!(output.status.success(), "{engine}: {}", said(&output));
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "bolt-7: 42 in stock", "{engine}: {}", said(&output));
        assert_eq!(seen, [Seen::Request("POST /rpc HTTP/1.1".to_string())], "{engine}");
    }

    let not_trusting = project(CALLS_THE_MCP_SERVER, MCP_SERVER, &authority.pem);
    let mut answers = Vec::new();
    for (engine, output, seen) in on_both_engines(not_trusting.path(), &server) {
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        assert!(stdout.starts_with("refused: "), "{engine}: the program is told the call failed: {}", said(&output));
        assert!(stdout.contains("POST `https://mcp.internal.example/rpc` was not sent"), "{engine}: {stdout}");
        assert!(stdout.contains("no trusted certificate authority signed"), "{engine}: {stdout}");
        assert!(!seen.is_empty() && seen.iter().all(|seen| *seen == Seen::HandshakeRefused), "{engine}: {seen:?}");
        answers.push(stdout);
    }
    assert_eq!(answers[0], answers[1], "both engines give the program the same reason");
}

/// The test server is asked what it saw only after it has recorded it. A
/// client that refuses the certificate can be gone before the server's
/// thread notices the handshake ended; asked at that moment, the server
/// used to answer that it saw nothing, and the tests above failed on a
/// loaded machine with "no request crossed: []".
#[test]
fn the_test_server_says_what_it_saw_only_once_it_has_recorded_it() {
    use std::io::{Read, Write};
    let authority = make_authority("Company Authority", &[MODEL_HOST, MCP_HOST]);
    let server = Server::start(&authority, company_servers);
    let address = server.proxy.trim_start_matches("http://").to_string();
    // A client that opens the tunnel, then leaves without a handshake, a
    // while after this test has already asked what the server saw.
    let mut client = std::net::TcpStream::connect(&address).unwrap();
    write!(client, "CONNECT {MODEL_HOST}:443 HTTP/1.1\r\nHost: {MODEL_HOST}:443\r\n\r\n").unwrap();
    let mut established = [0u8; 39];
    client.read_exact(&mut established).unwrap();
    assert!(established.starts_with(b"HTTP/1.1 200"), "the tunnel opened");
    let leaves_later = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        drop(client);
    });
    assert_eq!(server.take(), [Seen::HandshakeRefused], "the server waits for the connection it is still answering");
    leaves_later.join().unwrap();
    assert_eq!(server.take(), [], "and nothing is left over for the next question");
}
