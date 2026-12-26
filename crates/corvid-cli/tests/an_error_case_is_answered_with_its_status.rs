//! A case of an error type written with `@status(code)` is answered with
//! that status when a route or an action returns it, on `corvid serve` and
//! on a built server alike. A case with no status of its own is answered
//! `422`, as is an error that is not a case. The body is the value
//! returned, unchanged, and the application contract and OpenAPI list
//! each status.

mod serve_support;

use std::process::{Child, Command};

const LIBRARY: &str = r#"public type LendError:
    @status(404)
    | NotFound
    @status(503)
    | CatalogueDown(until: String)
    | Banned

action lend(book: Int) -> Result<Int, LendError> requires anyone:
    if book == 1:
        return Err(NotFound)
    if book == 2:
        return Err(CatalogueDown("later"))
    if book == 3:
        return Err(Banned)
    return Ok(book)

traces: none

server library:
    route GET "/lend/{book: Int}" -> json Result<Int, LendError>:
        if path.book == 1:
            return Err(NotFound)
        if path.book == 2:
            return Err(CatalogueDown("later"))
        if path.book == 3:
            return Err(Banned)
        return Ok(path.book)

    route GET "/plain/{book: Int}" -> json Result<Int, String>:
        if path.book == 1:
            return Err("no")
        return Ok(path.book)
"#;

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn both_servers(dir: &std::path::Path) -> (Running, Running) {
    let mut built = serve_support::built_server(dir);
    let (child, port) = serve_support::serve_on_its_own_port(&mut built);
    let built = Running(child, port);
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve);
    (Running(child, port), built)
}

fn ask(port: u16, method: &str, path: &str, body: &str) -> (u16, serde_json::Value) {
    let (status, _, body) = serve_support::request(port, method, path, body, &[]).expect("the server answers");
    (status, body)
}

#[test]
fn each_error_case_is_answered_with_its_own_status_on_both_servers() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), LIBRARY).unwrap();
    let (served, built) = both_servers(dir.path());
    let case = |name: &str, fields: serde_json::Value| {
        serde_json::json!({ "tag": "err", "err": { "tag": "variant", "type": "LendError", "variant": name, "fields": fields } })
    };
    let expected = [
        (404, case("NotFound", serde_json::json!([]))),
        (503, case("CatalogueDown", serde_json::json!(["later"]))),
        (422, case("Banned", serde_json::json!([]))),
        (200, serde_json::json!({ "tag": "ok", "ok": 4 })),
    ];
    for (book, (status, body)) in (1..=4).zip(&expected) {
        for (method, path, sent) in [("GET", format!("/lend/{book}"), String::new()), ("POST", "/actions/lend".to_string(), format!(r#"{{"book":{book}}}"#))] {
            let from_serve = ask(served.1, method, &path, &sent);
            let from_built = ask(built.1, method, &path, &sent);
            assert_eq!(from_serve.0, *status, "`corvid serve` on {method} {path}: {from_serve:?}");
            assert_eq!(&from_serve.1, body, "`corvid serve` on {method} {path}");
            assert_eq!(from_built, from_serve, "{method} {path}: the built server, then `corvid serve`");
        }
    }
    // An error that is not a case keeps the error type's status.
    assert_eq!(ask(served.1, "GET", "/plain/1", ""), ask(built.1, "GET", "/plain/1", ""));
    assert_eq!(ask(served.1, "GET", "/plain/1", "").0, 422);

    // What the servers answer is what each publishes.
    for port in [served.1, built.1] {
        let (status, openapi) = ask(port, "GET", "/openapi.json", "");
        assert_eq!(status, 200, "{openapi}");
        for path in ["/lend/{book}", "/actions/lend"] {
            let method = if path.starts_with("/actions") { "post" } else { "get" };
            let responses = &openapi["paths"][path][method]["responses"];
            for status in ["404", "422", "503"] {
                assert_eq!(responses[status]["content"]["application/json"]["schema"]["properties"]["tag"]["const"], "err", "{path} {status}: {responses}");
            }
        }
    }
}
