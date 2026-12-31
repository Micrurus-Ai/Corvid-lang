//! A model, embedding or MCP call that fails never prints a key or token
//! carried in the address it was sent to. reqwest names the whole address
//! in its errors, and those errors become what a person reads, a log line
//! and a trace's recorded failure; every such path strips the query and
//! the credentials first (`http_redact`).
//!
//! Each kind of failure that names the address is held here: a send that
//! cannot connect, an answer cut off while it is read whole, an answer cut
//! off while it streams, an HTTP error naming the configured server, and
//! each place an address a developer writes is used (an OpenAI-compatible
//! server, `OLLAMA_BASE_URL`, an Ollama embedder, an MCP server's `url`).
//! Gemini's key in a failed send is held in `gemini_integration.rs`. Every
//! secret here is a fake made for the test.

use std::io::{Read, Write};
use std::net::TcpListener;

use corvid_runtime::rag::{OllamaEmbedder, RagEmbedder};
use corvid_runtime::{GeminiAdapter, LlmAdapter, LlmRequest, OllamaAdapter, OpenAiCompatibleAdapter};

#[path = "support/closed_port.rs"]
mod closed_port;
use closed_port::closed_port;

const KEY: &str = "fake-key-for-a-test";
const PASSWORD: &str = "fake-password-for-a-test";

fn request(model: &str) -> LlmRequest {
    LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "judge".into(),
        model: model.into(),
        rendered: "Judge it.".into(),
        args: vec![],
        sampling: Default::default(),
        messages: Vec::new(),
        output_schema: None,
    }
}

/// An address on a port nothing listens on, carrying a password and a key.
fn closed_address() -> String {
    format!("http://someone:{PASSWORD}@127.0.0.1:{}", closed_port())
}

/// A server that answers every connection with `reply` and then closes.
fn answering(reply: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(mut socket) = socket else { continue };
            let mut buffer = [0u8; 65536];
            let _ = socket.read(&mut buffer);
            let _ = socket.write_all(reply.as_bytes());
        }
    });
    address
}

/// An answer that promises more than it sends, so reading it fails.
const CUT_OFF: &str = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 1000\r\nconnection: close\r\n\r\n{\"candi";
/// A stream that promises more than it sends.
const CUT_OFF_STREAM: &str =
    "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: 1000\r\nconnection: close\r\n\r\ndata: {\"candi";
const SERVER_ERROR: &str = "HTTP/1.1 500 Internal Server Error\r\ncontent-length: 4\r\nconnection: close\r\n\r\nbusy";

fn assert_no_secret(what: &str, message: &str) {
    assert!(!message.contains(KEY), "{what} printed the key");
    assert!(!message.contains(PASSWORD), "{what} printed the password");
}

/// The port stays refused while other servers of these tests are given
/// theirs: one of them once got the port this file had given back.
#[test]
fn a_closed_port_is_given_to_no_server() {
    let closed = closed_port();
    let others: Vec<TcpListener> = (0..200).map(|_| TcpListener::bind("127.0.0.1:0").unwrap()).collect();
    assert!(others.iter().all(|other| other.local_addr().unwrap().port() != closed));
    assert!(TcpListener::bind(("127.0.0.1", closed)).is_err(), "the port is taken");
    assert!(std::net::TcpStream::connect(("127.0.0.1", closed)).is_err(), "and nothing answers on it");
}

#[tokio::test]
async fn an_answer_cut_off_while_read_does_not_print_the_key() {
    let adapter = GeminiAdapter::new(KEY).with_base_url(answering(CUT_OFF));
    let error = adapter.call(&request("gemini-2.5-flash").as_ref()).await.expect_err("the answer is cut off").to_string();
    assert!(error.contains("reading response body failed"), "the failure is reported: {error}");
    assert_no_secret("a cut-off answer", &error);
}

#[tokio::test]
async fn an_answer_cut_off_while_streaming_does_not_print_the_key() {
    use futures::StreamExt;
    let adapter = GeminiAdapter::new(KEY).with_base_url(answering(CUT_OFF_STREAM));
    let req = request("gemini-2.5-flash");
    let mut stream = adapter.stream(&req.as_ref()).await.expect("the stream starts");
    let mut failure = None;
    while let Some(chunk) = stream.next().await {
        if let Err(error) = chunk {
            failure = Some(error.to_string());
            break;
        }
    }
    let error = failure.expect("the stream is cut off");
    assert!(error.contains("stream read failed"), "the failure is reported: {error}");
    assert_no_secret("a cut-off stream", &error);
}

#[tokio::test]
async fn an_openai_compatible_servers_address_is_shown_without_its_secrets() {
    let adapter = OpenAiCompatibleAdapter::new("");
    let failed = adapter
        .call(&request(&format!("openai-compat:{}/v1?token={KEY}:company-model", closed_address())).as_ref())
        .await
        .expect_err("nothing listens there")
        .to_string();
    assert!(failed.contains("HTTP send failed (server `http://127.0.0.1:"), "the server is named: {failed}");
    assert_no_secret("a failed send to an OpenAI-compatible server", &failed);

    let busy = answering(SERVER_ERROR).replace("http://", &format!("http://someone:{PASSWORD}@"));
    let refused = adapter
        .call(&request(&format!("openai-compat:{busy}/v1?token={KEY}:company-model")).as_ref())
        .await
        .expect_err("the server answers 500")
        .to_string();
    assert!(refused.contains("HTTP 500"), "the status is reported: {refused}");
    assert_no_secret("an HTTP error from an OpenAI-compatible server", &refused);
}

#[tokio::test]
async fn an_ollama_address_is_shown_without_its_secrets() {
    let adapter = OllamaAdapter::new().with_base_url(format!("{}?token={KEY}", closed_address()));
    let req = request("ollama:llama3");
    let failed = adapter.call(&req.as_ref()).await.expect_err("nothing listens there").to_string();
    assert!(failed.contains("is Ollama running at http://127.0.0.1:"), "the server is named: {failed}");
    assert_no_secret("a failed Ollama call", &failed);
    let streamed = adapter.stream(&req.as_ref()).await.err().expect("nothing listens there").to_string();
    assert_no_secret("a failed Ollama stream", &streamed);
}

#[tokio::test]
async fn an_ollama_embedders_address_is_shown_without_its_secrets() {
    let embedder = OllamaEmbedder::new("nomic-embed-text").with_endpoint(format!("{}?token={KEY}", closed_address()));
    let failed = embedder.embed(&["a text".to_string()]).await.expect_err("nothing listens there").to_string();
    assert!(failed.contains("HTTP send failed"), "the failure is reported: {failed}");
    assert_no_secret("a failed embedding", &failed);
}

#[tokio::test]
async fn an_mcp_servers_address_is_shown_without_its_secrets() {
    let servers = std::collections::HashMap::from([(
        "company".to_string(),
        corvid_runtime::mcp::McpServerConfig {
            command: Vec::new(),
            url: Some(format!("{}/rpc?token={KEY}", closed_address())),
            trusted: true,
        },
    )]);
    let mcp = corvid_runtime::mcp::McpRuntime::new(servers);
    let failed = mcp.call("company", "lookup", serde_json::json!({})).await.expect_err("nothing listens there").to_string();
    assert!(failed.contains("HTTP send failed"), "the failure is reported: {failed}");
    assert_no_secret("a failed MCP call", &failed);
}
