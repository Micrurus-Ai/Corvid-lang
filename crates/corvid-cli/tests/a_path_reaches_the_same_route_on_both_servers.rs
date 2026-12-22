//! A path reaches a route only as the route declares it, on both servers
//! (market readiness item 259). A tester of 0.2.7-beta.2 found a built
//! server running `POST "/order"` for `POST /order/` and storing the row,
//! while `corvid serve` answered `404`; `GET /closed/` and `/closed//`
//! were the route's page on one server and `404` on the other.
//!
//! The same program runs under `corvid serve` and as a built server, each
//! with a database of its own, and each request is answered alike: the
//! same status, media type and body. A trailing or doubled slash is
//! another path, answered `404`; a path segment is decoded alike; a query
//! string is not part of the path; and the rows each server stored are
//! the same.

mod serve_support;

use std::path::Path;
use std::process::{Child, Command};

const SHOP: &str = r#"traces: none

database shop:
    engine: sqlite
    location: "shop.sqlite"

table Sale:
    key id: Int numbered
    quantity: Int

type Order:
    quantity: Int

server store:
    route POST "/order" form Order -> json Sale:
        return Sale.add(body.quantity)

    route GET "/closed" -> html:
        return status 422 "<h1>Closed</h1>"

    route GET "/sales/{id: Int}" -> json Int:
        return match Sale.get(path.id):
            Some(sale) -> sale.quantity
            None -> 0

    route GET "/echo/{word}" -> json String:
        return path.word

    route GET "/echo/plain" -> json String:
        return "the plain page"
"#;

/// A server; stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn corvid(dir: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .expect("run corvid");
    assert!(out.status.success(), "corvid {args:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

/// A project holding the program and its migrated database.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), SHOP).unwrap();
    corvid(dir.path(), &["migrate", "plan", "main.cor"]);
    corvid(dir.path(), &["migrate", "up", "--database", "shop.sqlite"]);
    dir
}

/// What a server answered: its status, its media type and its body.
#[derive(Debug, PartialEq)]
struct Answered {
    status: u16,
    media_type: Option<String>,
    body: String,
}

fn ask(port: u16, method: &str, path: &str, form: &str) -> Answered {
    let (status, headers, body) = serve_support::request_as(port, method, path, "application/x-www-form-urlencoded", form, &[])
        .unwrap_or_else(|| panic!("{method} {path}: the server answers"));
    let media_type = headers
        .iter()
        .find(|(name, _)| name == "content-type")
        .map(|(_, value)| value.split(';').next().unwrap_or_default().trim().to_string());
    Answered { status, media_type, body: body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()) }
}

#[test]
fn a_trailing_or_doubled_slash_is_another_path_on_both_servers() {
    let served_dir = project();
    let built_dir = project();
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(served_dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve);
    let served = Running(child, port);
    let mut built = serve_support::built_server(built_dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut built);
    let built = Running(child, port);

    // Each request, in order, and the status `corvid serve` gives it.
    let asked: [(&str, &str, &str, u16); 26] = [
        ("GET", "/closed", "", 422),
        ("GET", "/closed/", "", 404),
        ("GET", "/closed//", "", 404),
        ("GET", "//closed", "", 404),
        ("POST", "/order", "quantity=3", 200),
        ("POST", "/order/", "quantity=5", 404),
        ("POST", "/order//", "quantity=7", 404),
        ("POST", "/order?from=list", "quantity=4", 200),
        ("GET", "/sales/1", "", 200),
        ("GET", "/sales/1/", "", 404),
        ("GET", "/sales//1", "", 404),
        ("GET", "/sales/", "", 404),
        ("GET", "/sales/2", "", 200),
        ("GET", "/sales/3", "", 200),
        ("GET", "/sales/1?kind=all", "", 200),
        ("GET", "/sales/one", "", 400),
        ("GET", "/echo/caf%C3%A9", "", 200),
        ("GET", "/echo/a%2Fb", "", 200),
        ("GET", "/echo/50%25", "", 200),
        ("GET", "/echo/word/", "", 404),
        ("GET", "/echo/%FF", "", 404),
        ("GET", "/echo", "", 404),
        ("GET", "/echo/plain", "", 200),
        // The paths each server answers itself keep the same rule.
        ("GET", "/__approvals/", "", 404),
        ("GET", "/__approvals//approve", "", 404),
        ("GET", "/__activity/", "", 404),
    ];
    for (method, path, form, status) in asked {
        let from_serve = ask(served.1, method, path, form);
        assert_eq!(from_serve.status, status, "{method} {path} on corvid serve: {from_serve:?}");
        let from_built = ask(built.1, method, path, form);
        assert_eq!(from_built, from_serve, "{method} {path}: the two servers answer alike");
    }

    // The rows each server stored: the two orders that reached the route,
    // and none for the paths that did not.
    for (path, quantity) in [("/sales/1", "3"), ("/sales/2", "4"), ("/sales/3", "0")] {
        assert_eq!(ask(served.1, "GET", path, "").body, quantity, "{path} on corvid serve");
        assert_eq!(ask(built.1, "GET", path, "").body, quantity, "{path} on the built server");
    }
    // A segment is decoded once, alike.
    // (`ask` reads a JSON string's text.)
    assert_eq!(ask(served.1, "GET", "/echo/caf%C3%A9", "").body, "café");
    assert_eq!(ask(served.1, "GET", "/echo/a%2Fb", "").body, "a/b");
    assert_eq!(ask(served.1, "GET", "/echo/50%25", "").body, "50%");
    // A path written out in full reaches its route before one that takes
    // any segment there, whichever is declared first.
    assert_eq!(ask(served.1, "GET", "/echo/plain", "").body, "the plain page");
}
