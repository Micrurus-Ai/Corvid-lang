//! `GET /openapi.json` on both servers: `corvid serve` and the server
//! `corvid build --target server` makes describe the program's API with
//! the same document, made from its contract by one function
//! (`corvid_abi::openapi::emit_openapi`). A tool pointed at a deployed
//! built server finds what it would find under `corvid serve`.

mod serve_support;

use std::process::{Child, Command, Stdio};

const PROGRAM: &str = r#"traces: none

type Order:
    item: String
    count: Int

server shop:
    route GET "/orders/{id: Int}" -> json Int:
        return path.id

    route POST "/orders" body Order -> json String:
        return body.item
"#;

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(mut command: Command) -> (Running, u16) {
    let (child, port) = serve_support::serve_on_its_own_port(command.stderr(Stdio::inherit()));
    (Running(child), port)
}

/// The status, the content type and the document `GET /openapi.json` answers.
fn openapi(port: u16) -> (u16, String, serde_json::Value) {
    let (status, headers, body) = serve_support::request(port, "GET", "/openapi.json", "", &[]).expect("an answer");
    let content_type = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| value.clone())
        .unwrap_or_default();
    (status, content_type, body)
}

#[test]
fn both_servers_serve_the_same_openapi_document() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let served = {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").current_dir(dir.path());
        command
    };
    let (serve, serve_port) = start(served);
    let from_serve = openapi(serve_port);
    drop(serve);
    let (built, built_port) = start(serve_support::built_server(dir.path()));
    let from_built = openapi(built_port);
    drop(built);

    assert_eq!(from_serve.0, 200);
    assert!(from_serve.1.starts_with("application/json"), "{}", from_serve.1);
    assert_eq!(from_serve.2["openapi"].as_str().map(|v| v.starts_with("3.1")), Some(true), "{:#}", from_serve.2);
    assert!(from_serve.2["paths"]["/orders"]["post"].is_object(), "{:#}", from_serve.2);
    assert_eq!(from_built, from_serve, "the built server describes the program as corvid serve does");
}
