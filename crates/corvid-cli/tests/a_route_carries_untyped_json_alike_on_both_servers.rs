//! A route that answers a `JsonValue`, takes one as its body, or takes and
//! answers a record holding one, is answered alike by `corvid serve` and a
//! built server: the JSON passes through as it came, a float keeps its
//! decimal point, and a body that is not JSON is refused in the same words.
//! A built server refused such a route by name before.

mod serve_support;

use std::process::{Child, Command};

const APP: &str = r#"import "std:json" use json_parse

type Filed:
    note: String
    order: JsonValue

traces: none

server shop:
    route GET "/sample" -> json Result<JsonValue, String>:
        return json_parse("{\"items\":[1,2.5,\"x\"],\"gift\":null}")

    route POST "/echo" body JsonValue -> json JsonValue:
        return body

    route POST "/file" body Filed -> json Filed:
        return Filed("filed " + body.note, body.order)
"#;

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `corvid serve` and the built server of the program.
fn both_servers(dir: &std::path::Path) -> (Running, Running) {
    let mut built = serve_support::built_server(dir);
    let (child, port) = serve_support::serve_on_its_own_port(&mut built);
    let built = Running(child, port);
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve);
    (Running(child, port), built)
}

/// A server's status, media type and body text.
fn ask(port: u16, method: &str, path: &str, body: &str) -> (u16, Option<String>, String) {
    let headers = vec![("Content-Type".to_string(), "application/json".to_string())];
    let (status, headers, body) = serve_support::request(port, method, path, body, &headers).expect("the server answers");
    let media = headers
        .iter()
        .find(|(header, _)| header == "content-type")
        .map(|(_, value)| value.split(';').next().unwrap_or_default().trim().to_string());
    (status, media, body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()))
}

#[test]
fn a_route_carries_untyped_json_alike_on_both_servers() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), APP).unwrap();
    let (served, built) = both_servers(dir.path());

    let order = r#"{"items":[1,{"sku":"a\"b"}],"price":2.0,"gift":null}"#;
    let cases = [
        ("GET", "/sample", String::new(), 200, Some(r#"{"ok":{"gift":null,"items":[1,2.5,"x"]},"tag":"ok"}"#.to_string())),
        ("POST", "/echo", order.to_string(), 200, Some(r#"{"gift":null,"items":[1,{"sku":"a\"b"}],"price":2.0}"#.to_string())),
        ("POST", "/echo", "7".to_string(), 200, Some("7".to_string())),
        ("POST", "/file", format!(r#"{{"note":"fragile","order":{order}}}"#), 200, Some(r#"{"note":"filed fragile","order":{"gift":null,"items":[1,{"sku":"a\"b"}],"price":2.0}}"#.to_string())),
        // Not JSON: refused before the route runs, in the same words.
        ("POST", "/echo", "[1,2".to_string(), 400, None),
    ];
    for (method, path, body, status, expected) in &cases {
        let from_serve = ask(served.1, method, path, body);
        let from_built = ask(built.1, method, path, body);
        assert_eq!(from_serve.0, *status, "`corvid serve` on {method} {path} {body}: {from_serve:?}");
        assert_eq!(from_built, from_serve, "{method} {path} {body}: the built server, then `corvid serve`");
        assert_eq!(from_serve.1.as_deref(), Some("application/json"), "{from_serve:?}");
        let answered: serde_json::Value = serde_json::from_str(&from_serve.2).expect("a JSON body");
        match expected {
            Some(expected) => assert_eq!(answered, serde_json::from_str::<serde_json::Value>(expected).unwrap(), "{method} {path}"),
            None => assert_eq!(answered["error"], "invalid_json", "{answered}"),
        }
    }
}
