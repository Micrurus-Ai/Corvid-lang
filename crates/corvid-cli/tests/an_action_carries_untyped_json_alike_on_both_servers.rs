//! An action that takes or answers a `JsonValue`, alone or in a record, is
//! answered alike by `corvid serve` and a built server: the JSON passes
//! through as it came, a missing input and a body that is not JSON are
//! refused in the same words, a form that would carry one is refused with
//! the same `415`, and both publish the same description of the action. A
//! built server refused such an action by name before.

mod serve_support;

use std::process::{Child, Command};

const APP: &str = r#"type Filed:
    note: String
    order: JsonValue

traces: none

action file_order(order: JsonValue, note: String) -> JsonValue requires anyone:
    return order

action file_record(filed: Filed) -> Filed requires anyone:
    return Filed("filed " + filed.note, filed.order)

server shop:
    route GET "/ready" -> json Int:
        return 1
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
fn ask(port: u16, method: &str, path: &str, body: &str, media: &str) -> (u16, Option<String>, String) {
    let (status, headers, body) = serve_support::request_as(port, method, path, media, body, &[]).expect("the server answers");
    let media = headers
        .iter()
        .find(|(header, _)| header == "content-type")
        .map(|(_, value)| value.split(';').next().unwrap_or_default().trim().to_string());
    (status, media, body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()))
}

#[test]
fn an_action_carries_untyped_json_alike_on_both_servers() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), APP).unwrap();
    let (served, built) = both_servers(dir.path());

    const JSON: &str = "application/json";
    const FORM: &str = "application/x-www-form-urlencoded";
    let order = r#"{"items":[1,{"sku":"a\"b"}],"price":2.0,"gift":null}"#;
    let cases = [
        ("/actions/file_order", format!(r#"{{"order":{order},"note":"n"}}"#), JSON, 200, Some(order.to_string())),
        ("/actions/file_order", r#"{"order":7,"note":"n"}"#.to_string(), JSON, 200, Some("7".to_string())),
        (
            "/actions/file_record",
            format!(r#"{{"note":"fragile","order":{order}}}"#),
            JSON,
            200,
            Some(format!(r#"{{"note":"filed fragile","order":{order}}}"#)),
        ),
        // A missing input, a body that is not JSON, and a form, which has
        // no way to carry untyped JSON: each refused alike.
        ("/actions/file_order", r#"{"order":{"a":1}}"#.to_string(), JSON, 400, None),
        ("/actions/file_order", "[1,".to_string(), JSON, 400, None),
        ("/actions/file_order", "order=hello&note=n".to_string(), FORM, 415, None),
    ];
    for (path, body, media, status, expected) in &cases {
        let from_serve = ask(served.1, "POST", path, body, media);
        let from_built = ask(built.1, "POST", path, body, media);
        assert_eq!(from_serve.0, *status, "`corvid serve` on {path} {body}: {from_serve:?}");
        assert_eq!(from_built, from_serve, "{path} {body}: the built server, then `corvid serve`");
        if let Some(expected) = expected {
            let answered: serde_json::Value = serde_json::from_str(&from_serve.2).expect("a JSON body");
            assert_eq!(answered, serde_json::from_str::<serde_json::Value>(expected).unwrap(), "{path}");
            assert_eq!(from_serve.2.contains("2.0"), expected.contains("2.0"), "a float keeps its decimal point: {}", from_serve.2);
        }
    }

    // Both publish the same description of the two actions.
    let described = |port: u16| {
        let (status, _, openapi) = serve_support::request(port, "GET", "/openapi.json", "", &[]).expect("the description");
        assert_eq!(status, 200, "{openapi}");
        (openapi["paths"]["/actions/file_order"].clone(), openapi["paths"]["/actions/file_record"].clone())
    };
    assert_eq!(described(built.1), described(served.1), "the built server's description, then `corvid serve`'s");
}
