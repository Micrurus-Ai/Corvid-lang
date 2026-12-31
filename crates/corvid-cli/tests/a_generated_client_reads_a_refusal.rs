//! A generated Python client gives a script each refused value, with the
//! sentence to show beside its field, alike for a value the action refused
//! (`Type.field.check(value)`) and an input the server refused first, and
//! alike against `corvid serve` and a built server
//! (`docs/proposals/a-returned-refusal-in-a-generated-client.md`).

mod serve_support;

use std::path::Path;
use std::process::{Child, Command};

const PROGRAM: &str = r#"type Person:
    name: String where len_between(2, 60)
    points: Int where between(1, 9)

agent both(named: Refused, points: Int) -> List<Refused>:
    return match Person.points.check(points):
        Ok(_) -> [named]
        Err(scored) -> [named, scored]

action rename(name: String where not_blank) -> Result<String, Refused> requires anyone:
    return Person.name.check(name.trim())

action score(name: String, points: Int) -> Result<String, List<Refused>> requires anyone:
    return match Person.name.check(name.trim()):
        Ok(tidy) -> Ok(tidy)
        Err(named) -> Err(both(named, points))

action lend(days: Int) -> Result<Int, String> requires anyone:
    return Err("too long")

traces: none

server people:
    route GET "/tidy/{name}" -> json Result<String, Refused>:
        return Person.name.check(path.name)
"#;

const SCRIPT: &str = r#"
import os
from models import CorvidClient, CorvidHTTPError

client = CorvidClient(os.environ["APP_URL"])
for call in (lambda: client.rename(" Ada ").value, lambda: client.rename(" a "), lambda: client.rename(" "),
             lambda: client.score("a", 30), lambda: client.get_tidy_name("a"), lambda: client.lend(1)):
    try:
        print(call())
    except CorvidHTTPError as error:
        print(error.status, [(refused.path, refused.rule, refused.message) for refused in error.refused])
"#;

/// A server, stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn the_script(dir: &Path, command: &mut Command) -> Vec<String> {
    let (child, port) = serve_support::serve_on_its_own_port(command);
    let server = Running(child, port);
    let ran = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["-c", SCRIPT])
        .current_dir(dir.join("sdk"))
        .env("APP_URL", format!("http://127.0.0.1:{}", server.1))
        .output()
        .unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    String::from_utf8(ran.stdout).unwrap().lines().map(str::to_string).collect()
}

#[test]
fn a_script_reads_each_refused_value_alike_from_both_servers() {
    let app = tempfile::tempdir().unwrap();
    let dir = app.path();
    std::fs::write(dir.join("main.cor"), PROGRAM).unwrap();
    let made = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["generate", "sdk", "main.cor", "--language", "python", "--out", "sdk"])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));

    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    let served = the_script(dir, &mut serve);
    let name = "('name', 'len_between(2, 60)', 'Write text of 2 to 60 characters.')";
    assert_eq!(served.len(), 6, "{served:#?}");
    assert_eq!(served[0], "Ada");
    assert_eq!(served[1], format!("400 [{name}]"), "refused by the action");
    assert!(served[2].starts_with("400 [('name', 'not_blank', "), "refused before the action ran: {served:#?}");
    assert!(served[3].starts_with(&format!("400 [{name}, ('points', 'between(1, 9)', ")), "{served:#?}");
    assert_eq!(served[4], format!("400 [{name}]"), "refused by a route");
    assert_eq!(served[5], "Err(error='too long')", "any other error is still returned");

    assert_eq!(the_script(dir, &mut serve_support::built_server(dir)), served, "the built server first, `corvid serve` second");
}
