//! A `GET` route answers `HEAD` alike on both servers: the status and
//! headers a `GET` would have, and no body. A path that answers no `GET`
//! refuses `HEAD` with `405`, its `allow` header listing what it answers.
//! A built server used to refuse every `HEAD` with `405` while its own
//! `allow` header listed `HEAD`.

mod serve_support;

use std::process::{Child, Command, Stdio};

const PROGRAM: &str = r#"traces: none

server shop:
    route GET "/stock" -> json Int:
        return 12

    route POST "/orders" -> json String:
        return "taken"
"#;

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// What one request was answered with: the status, the headers both
/// servers are held to, and the body.
#[derive(Debug, PartialEq)]
struct Answered {
    status: u16,
    content_type: Option<String>,
    allow: Option<String>,
    body: serde_json::Value,
    /// Every header, as both servers are held to them.
    headers: Vec<(String, String)>,
}

fn ask(port: u16, method: &str, path: &str) -> Answered {
    let (status, headers, body) = serve_support::request(port, method, path, "", &[]).expect("the server answers");
    let header = |name: &str| headers.iter().find(|(header, _)| header == name).map(|(_, value)| value.clone());
    Answered { status, content_type: header("content-type"), allow: header("allow"), headers: serve_support::compared_headers(&headers), body }
}

fn the_requests(port: u16) -> Vec<(&'static str, Answered)> {
    vec![
        ("GET on a GET route", ask(port, "GET", "/stock")),
        ("HEAD on a GET route", ask(port, "HEAD", "/stock")),
        ("HEAD on a path with no GET route", ask(port, "HEAD", "/orders")),
    ]
}

#[test]
fn a_get_route_answers_head_alike_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("main.cor"), PROGRAM).unwrap();
    let served = {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(root).stdin(Stdio::null());
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        Running(child, port)
    };
    let from_serve = the_requests(served.1);
    drop(served);
    let built = {
        let mut command = serve_support::built_server(root);
        command.stdin(Stdio::null());
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        Running(child, port)
    };
    let from_built = the_requests(built.1);

    let get = &from_serve[0].1;
    assert_eq!((get.status, &get.body), (200, &serde_json::json!(12)), "{get:?}");
    let head = &from_serve[1].1;
    assert_eq!(head.status, 200, "{head:?}");
    assert_eq!(head.body, serde_json::json!(""), "a HEAD answer has no body: {head:?}");
    assert_eq!(head.content_type, get.content_type, "a HEAD answer has the GET's headers: {head:?}");
    let refused = &from_serve[2].1;
    assert_eq!((refused.status, refused.allow.as_deref()), (405, Some("POST")), "{refused:?}");

    for ((what, served), (_, built)) in from_serve.iter().zip(&from_built) {
        assert_eq!(served, built, "{what}: corvid serve answered {served:?}, the built server {built:?}");
    }
}
