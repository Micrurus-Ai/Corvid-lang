//! A project's public assets and the page script are served alike on both
//! servers: the same status, media type, `ETag`, `Cache-Control` and body,
//! and a request that sends back the `ETag` it was given is answered `304`
//! with no body. Corvid's look and the favicon are held alike too, as
//! both servers send them through the same caching rule. A built server
//! used to serve neither the assets nor the page script.

mod serve_support;

use std::process::{Child, Command, Stdio};

const PROGRAM: &str = r#"traces: none

server shop:
    route GET "/stock" -> json Int:
        return 12
"#;

const NOTICE: &str = "Open from nine to five.\n";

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
    etag: Option<String>,
    cache_control: Option<String>,
    body: serde_json::Value,
    /// Every header, as both servers are held to them.
    headers: Vec<(String, String)>,
}

fn ask(port: u16, path: &str, if_none_match: Option<&str>) -> Answered {
    let headers: Vec<(String, String)> =
        if_none_match.map(|tag| ("If-None-Match".to_string(), tag.to_string())).into_iter().collect();
    let (status, headers, body) = serve_support::request(port, "GET", path, "", &headers).expect("the server answers");
    let header = |name: &str| headers.iter().find(|(header, _)| header == name).map(|(_, value)| value.clone());
    Answered {
        status,
        content_type: header("content-type"),
        etag: header("etag"),
        cache_control: header("cache-control"),
        headers: serve_support::compared_headers(&headers),
        body,
    }
}

fn the_requests(port: u16) -> Vec<(&'static str, Answered)> {
    let notice = ask(port, "/assets/notice.txt", None);
    let again = ask(port, "/assets/notice.txt", notice.etag.as_deref());
    vec![
        ("an asset", notice),
        ("an asset asked for again with its ETag", again),
        ("the page script", ask(port, "/.well-known/corvid/stream.js", None)),
        ("Corvid's look", ask(port, corvid_runtime::page_look::LOOK_PATH, None)),
        ("the favicon", ask(port, corvid_runtime::page_icon::FAVICON_PATH, None)),
    ]
}

#[test]
fn a_projects_assets_and_the_page_script_are_served_alike_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("src/main.cor"), PROGRAM).unwrap();
    std::fs::write(root.join("assets/notice.txt"), NOTICE).unwrap();
    let served = {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "src/main.cor", "--listen", "127.0.0.1:0"]).current_dir(root).stdin(Stdio::null());
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        Running(child, port)
    };
    let from_serve = the_requests(served.1);
    drop(served);
    let built = {
        let mut command = serve_support::built_server_of(root, "src/main.cor");
        command.stdin(Stdio::null());
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        Running(child, port)
    };
    let from_built = the_requests(built.1);

    let notice = &from_serve[0].1;
    assert_eq!((notice.status, &notice.body), (200, &serde_json::json!(NOTICE)), "{notice:?}");
    assert!(notice.etag.is_some(), "an asset carries an ETag: {notice:?}");
    let again = &from_serve[1].1;
    assert_eq!((again.status, &again.body), (304, &serde_json::json!("")), "{again:?}");
    let script = &from_serve[2].1;
    assert_eq!(script.status, 200, "{script:?}");

    for ((what, served), (_, built)) in from_serve.iter().zip(&from_built) {
        assert_eq!(served, built, "{what}: corvid serve answered {served:?}, the built server {built:?}");
    }
}

#[test]
fn a_route_at_an_assets_address_is_refused_alike_by_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(
        root.join("src/main.cor"),
        "traces: none\n\nserver shop:\n    route GET \"/assets/notice.txt\" -> json Int:\n        return 12\n",
    )
    .unwrap();
    std::fs::write(root.join("assets/notice.txt"), NOTICE).unwrap();
    let words = "GET /assets/notice.txt is already declared and cannot serve a public asset";
    let served = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["serve", "src/main.cor", "--listen", "127.0.0.1:0"])
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["build", "src/main.cor", "--target=server"])
        .current_dir(root)
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .unwrap();
    for (what, out) in [("corvid serve", served), ("corvid build", built)] {
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && said.contains(words), "{what} said: {said}");
    }
}
