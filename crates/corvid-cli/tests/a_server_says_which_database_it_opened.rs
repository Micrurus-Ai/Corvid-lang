//! A relative `location` is read from the directory a server is started
//! in. Started from another directory, `corvid serve` and a built server
//! used to open the file there, which made an empty one, and refuse to
//! start because the tables did not exist, without naming the file
//! (readiness item 232). Each now refuses without making a file, and
//! names the file it looked at and the directory it read it from, in the
//! same words. Each test runs the real `corvid` and the server it builds.

mod serve_support;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DESK: &str = r#"database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket:
    key id: String
    subject: String

traces: none

server desk_api:
    route GET "/tickets" -> json Int:
        return Ticket.all().length()
"#;

fn corvid(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn server_binary(dir: &Path) -> PathBuf {
    dir.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" })
}

/// Run `command` in `dir`, which must stop with a failure within 20
/// seconds, and return what it said.
fn refused_start(mut command: Command, dir: &Path) -> String {
    let mut child = command
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the server");
    let waited = Instant::now();
    let stopped = loop {
        if child.try_wait().unwrap().is_some() {
            break true;
        }
        if waited.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            break false;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let out = child.wait_with_output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(stopped, "the server started, and was still running after 20 seconds: {said}");
    assert!(!out.status.success(), "{said}");
    said
}

/// What each server says when started from `elsewhere`: `corvid serve`
/// first, then the built server.
fn both_refuse(project: &Path, elsewhere: &Path) -> [String; 2] {
    let mut served = Command::new(env!("CARGO_BIN_EXE_corvid"));
    served.args(["serve", project.join("main.cor").to_str().unwrap(), "--listen", "127.0.0.1:0"]);
    let mut built = Command::new(server_binary(project));
    built.env("CORVID_PORT", "0");
    [refused_start(served, elsewhere), refused_start(built, elsewhere)]
}

/// The line that ends the refusal, naming the database's file.
fn file_line(said: &str) -> &str {
    said.lines().find(|line| line.starts_with("database `desk` ")).unwrap_or_else(|| panic!("no line names the database's file: {said}"))
}

#[test]
fn a_server_started_elsewhere_names_the_file_and_makes_none() {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("main.cor"), DESK).unwrap();
    let (planned, said) = corvid(project.path(), &["migrate", "plan", "main.cor"]);
    assert!(planned, "{said}");
    // `corvid migrate up` still makes the database's file.
    let (applied, said) = corvid(project.path(), &["migrate", "up", "--database", "desk.sqlite"]);
    assert!(applied, "{said}");
    assert!(project.path().join("desk.sqlite").is_file(), "`corvid migrate up` makes the file: {said}");
    let (built, said) = corvid(project.path(), &["build", "main.cor", "--target=server"]);
    assert!(built, "server build failed:\n{said}");

    // Started from another directory, where there is no `desk.sqlite`.
    let elsewhere = tempfile::tempdir().unwrap();
    let name = elsewhere.path().file_name().unwrap().to_str().unwrap().to_string();
    let [served, built] = both_refuse(project.path(), elsewhere.path());
    for (server, said) in [("corvid serve", &served), ("main_server", &built)] {
        assert!(said.contains(&format!("`{server}` did not start: table `Ticket` of database `desk` does not exist yet")), "{said}");
        let line = file_line(said);
        assert!(line.starts_with("database `desk` has no file at `"), "{said}");
        assert!(
            line.contains("desk.sqlite`: its location `desk.sqlite` is read from the directory the program was started in, `")
                && line.contains("`; start from the directory that holds the database, or make it from the project's directory with `corvid migrate up --database "),
            "{said}"
        );
        assert!(line.contains(&name), "the directory it was started in is named: {said}");
        assert!(!elsewhere.path().join("desk.sqlite").exists(), "{server} made an empty database file: {said}");
    }
    assert_eq!(file_line(&served), file_line(&built), "both servers say the same");
    let advised = file_line(&served).rsplit_once("`corvid migrate up --database ").unwrap().1.trim_end_matches('`').trim_matches('"').to_string();

    // An empty file there (one an earlier release made, say) is named as
    // the file that was opened.
    std::fs::write(elsewhere.path().join("desk.sqlite"), b"").unwrap();
    let [served, built] = both_refuse(project.path(), elsewhere.path());
    for said in [&served, &built] {
        let line = file_line(said);
        assert!(line.starts_with("database `desk` is the file `") && line.contains(&name), "{said}");
        assert!(line.ends_with("`"), "{said}");
    }
    assert_eq!(file_line(&served), file_line(&built), "both servers say the same");

    // The command the refusal names, run from the project's directory,
    // makes the database where the server looked for it.
    std::fs::remove_file(elsewhere.path().join("desk.sqlite")).unwrap();
    let (applied, said) = corvid(project.path(), &["migrate", "up", "--database", &advised]);
    assert!(applied, "{said}");
    assert!(std::fs::metadata(elsewhere.path().join("desk.sqlite")).unwrap().len() > 0, "{said}");
}
