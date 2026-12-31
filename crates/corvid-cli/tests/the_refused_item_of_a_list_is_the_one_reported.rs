//! A list sent as text, one name repeated, that is refused for one of its
//! items: the refusal shows that item, and not the first one sent, on both
//! servers, for a query and for an action's form. (A route's form holds no list.)

mod serve_support;

use std::process::{Child, Command};

const DAYS: &str = r#"choice Size:
    Small
    Large

type Trip:
    days: List<Int>

type Order:
    sizes: List<Size>

action pack(days: List<Int>) -> Int requires anyone:
    return days.length()

traces: none

server trips:
    route GET "/trips" query Trip -> json Int:
        return query.days.length()

    route GET "/orders" query Order -> json Int:
        return query.sizes.length()
"#;

const FORM: &str = "application/x-www-form-urlencoded";

/// A server, its port, and the folder it runs in, removed only once the
/// server is stopped.
struct Running(Child, u16, #[allow(dead_code)] tempfile::TempDir);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn running(build: bool) -> Running {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), DAYS).unwrap();
    let mut command = if build {
        serve_support::built_server(dir.path())
    } else {
        let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
        serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
        serve
    };
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Running(child, port, dir)
}

#[test]
fn the_refused_item_of_a_list_is_the_one_reported_on_both_servers() {
    let (served, built) = (running(false), running(true));
    for (method, path, body, item) in [
        ("GET", "/trips?days=1&days=two&days=3", "", "two"),
        ("GET", "/trips?days=one&days=2", "", "one"),
        ("GET", "/orders?sizes=Small&sizes=Huge&sizes=Tiny", "", "Huge"),
        ("POST", "/actions/pack", "days=4&days=5&days=", ""),
    ] {
        let answer = |server: &Running| {
            let (status, _, json) = serve_support::request_as(server.1, method, path, FORM, body, &[]).expect("the server answers");
            (status, json)
        };
        let (status, from_serve) = answer(&served);
        assert_eq!(status, 400, "{path} {body}: {from_serve}");
        assert_eq!(from_serve["refused"][0]["value"], item, "{path} {body}: {from_serve}");
        assert_eq!(answer(&built), (400, from_serve), "{path} {body}: the two servers answer alike");
    }
}
