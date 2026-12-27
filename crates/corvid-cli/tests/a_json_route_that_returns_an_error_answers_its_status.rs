//! A route declared `-> json Result<T, E>` that returns `Err(...)` is
//! answered with the status its error type gives, by the rule an action's
//! returned error is answered with (`corvid_runtime::action_status`): `422`,
//! or `409` when the error is a conflict. It was answered `200` with the
//! error as its body, on both servers, so a program reading the status saw
//! success (market readiness item 250).
//!
//! The same program runs under `corvid serve` and as a built server, and
//! both answer each request alike, status, media type and body: an `Ok` is
//! `200`, an `Err` of the route's own `422`, a conflict `409`. The body is
//! the value the route returned, unchanged, and is the body an action
//! answers for the same error. A browser asking for a page is shown the
//! error's own words.

mod serve_support;

use std::process::{Child, Command};

const BOARD: &str = r#"type Move:
    card: Int
    to: String

action spend(amount: Int) -> Result<Int, String> requires anyone:
    if amount > 10:
        return Err("too much <for now>")
    return Ok(amount)

traces: none

server board:
    route GET "/spend/{amount: Int}" -> json Result<Int, String>:
        if path.amount > 10:
            return Err("too much <for now>")
        return Ok(path.amount)

    route GET "/claim/{card: Int}" -> json Result<Move, Conflict<Move>>:
        if path.card > 2:
            return Err(Taken(Move(path.card, "Done")))
        return Ok(Move(path.card, "Doing"))

    route POST "/moves" body Move -> json Result<Move, String>:
        if body.to == "":
            return Err("say where it goes")
        return Ok(body)

    route GET "/count" -> json Int:
        return 3
"#;

const BROWSER: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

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

/// What a server answered: its status, its media type, and its body as
/// text.
#[derive(Debug, Clone, PartialEq)]
struct Answered {
    status: u16,
    media_type: Option<String>,
    body: String,
}

fn ask(port: u16, method: &str, path: &str, body: &str, browser: bool) -> Answered {
    let headers = if browser {
        vec![("Accept".to_string(), BROWSER.to_string()), ("Referer".to_string(), "http://localhost/".to_string())]
    } else {
        Vec::new()
    };
    let (status, headers, body) = serve_support::request(port, method, path, body, &headers).expect("the server answers");
    let header = |name: &str| headers.iter().find(|(header, _)| header == name).map(|(_, value)| value.clone());
    Answered {
        status,
        media_type: header("content-type").map(|value| value.split(';').next().unwrap_or_default().trim().to_string()),
        body: body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()),
    }
}

#[test]
fn a_json_route_that_returns_an_error_answers_its_status_on_both_servers() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), BOARD).unwrap();
    let (served, built) = both_servers(dir.path());

    // The method, the path, the body, the status, and the body expected.
    let cases: [(&str, &str, &str, u16, serde_json::Value); 7] = [
        ("GET", "/spend/5", "", 200, serde_json::json!({ "tag": "ok", "ok": 5 })),
        ("GET", "/spend/50", "", 422, serde_json::json!({ "tag": "err", "err": "too much <for now>" })),
        ("GET", "/claim/1", "", 200, serde_json::json!({ "tag": "ok", "ok": { "card": 1, "to": "Doing" } })),
        ("GET", "/claim/3", "", 409, serde_json::Value::Null),
        ("POST", "/moves", r#"{"card":4,"to":"Done"}"#, 200, serde_json::json!({ "tag": "ok", "ok": { "card": 4, "to": "Done" } })),
        ("POST", "/moves", r#"{"card":4,"to":""}"#, 422, serde_json::json!({ "tag": "err", "err": "say where it goes" })),
        // A route that cannot return an error is answered as before.
        ("GET", "/count", "", 200, serde_json::json!(3)),
    ];
    for (method, path, body, status, expected) in &cases {
        let from_serve = ask(served.1, method, path, body, false);
        let from_built = ask(built.1, method, path, body, false);
        assert_eq!(from_serve.status, *status, "`corvid serve` on {method} {path}: {from_serve:?}");
        assert_eq!(from_built, from_serve, "{method} {path}: the built server, then `corvid serve`");
        assert_eq!(from_serve.media_type.as_deref(), Some("application/json"), "{method} {path}: {from_serve:?}");
        let answered: serde_json::Value = serde_json::from_str(&from_serve.body).expect("a JSON body");
        if expected.is_null() {
            // A conflict's body is the conflict the route returned.
            assert_eq!(answered["tag"], "err", "{answered}");
            assert!(from_serve.body.contains("Taken") && from_serve.body.contains("Done"), "{answered}");
        } else {
            assert_eq!(&answered, expected, "{method} {path}");
        }
    }

    // What the servers answer is what the published description says
    // (market readiness item 267): each status above is listed for its
    // path, with the case of the `Result` sent under it, and a route that
    // cannot return an error lists no such status. The contract reads the
    // status by the same function the two servers answer from.
    let (status, _, openapi) = serve_support::request(served.1, "GET", "/openapi.json", "", &[]).expect("the description");
    assert_eq!(status, 200, "{openapi}");
    let listed = |method: &str, path: &str| openapi["paths"][path][method.to_lowercase()]["responses"].clone();
    for (method, path, status, case) in [
        ("GET", "/spend/{amount}", "422", "err"),
        ("GET", "/spend/{amount}", "200", "ok"),
        ("GET", "/claim/{card}", "409", "err"),
        ("POST", "/moves", "422", "err"),
        ("POST", "/actions/spend", "422", "err"),
        ("POST", "/actions/spend", "200", "ok"),
    ] {
        let schema = &listed(method, path)[status]["content"]["application/json"]["schema"];
        assert_eq!(schema["properties"]["tag"]["const"], case, "{method} {path} {status}: {}", listed(method, path));
    }
    assert!(listed("GET", "/claim/{card}").get("422").is_none(), "a conflict is 409 only");
    let count = listed("GET", "/count");
    assert!(count.get("422").is_none() && count.get("409").is_none(), "{count}");

    // A route's returned error is the answer an action gives for the same
    // error: one status and one body.
    let action = ask(served.1, "POST", "/actions/spend", r#"{"amount":50}"#, false);
    let route = ask(served.1, "GET", "/spend/50", "", false);
    assert_eq!(action, route, "the action, then the route");
    assert_eq!(ask(built.1, "POST", "/actions/spend", r#"{"amount":50}"#, false), action, "the built server's action");

    // A browser asking for the route's answer as a page is shown the
    // error's own words, with the same status, by both servers.
    let from_serve = ask(served.1, "GET", "/spend/50", "", true);
    let from_built = ask(built.1, "GET", "/spend/50", "", true);
    assert_eq!(from_built, from_serve, "a browser: the built server, then `corvid serve`");
    assert_eq!((from_serve.status, from_serve.media_type.as_deref()), (422, Some("text/html")), "{from_serve:?}");
    assert!(from_serve.body.contains("too much &lt;for now&gt;"), "{}", from_serve.body);
    let ok = ask(served.1, "GET", "/spend/5", "", true);
    assert_eq!((ok.status, ok.media_type.as_deref()), (200, Some("application/json")), "an Ok is sent as it is: {ok:?}");
}
