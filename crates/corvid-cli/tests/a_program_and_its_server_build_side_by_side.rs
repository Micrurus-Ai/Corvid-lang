//! A project builds its program with `corvid build` and its server with
//! `corvid build --target server`, from one source, and each keeps working
//! after the other is built. Both builds once wrote `target/bin/main`, so
//! each broke the other: the program said "a route runner serves one
//! request", and the server would not start, blaming sign-ins or Python.

mod serve_support;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SHOP: &str = r#"traces: none

server shop:
    route GET "/price" -> json Int:
        return 7

agent main() -> Int:
    return 12
"#;

fn corvid(project: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(project)
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .unwrap();
    assert!(out.status.success(), "corvid {args:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

fn bin(project: &Path, name: &str) -> std::path::PathBuf {
    project.join("target").join("bin").join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

/// What the built program prints.
fn program_says(project: &Path) -> String {
    let out = Command::new(bin(project, "main")).current_dir(project).output().unwrap();
    assert!(out.status.success(), "the program: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn server(project: &Path) -> Command {
    let mut command = Command::new(project.join("target").join("server").join(format!("main_server{}", std::env::consts::EXE_SUFFIX)));
    command.env("CORVID_PORT", "0").current_dir(project);
    command
}

/// What the built server answers at `/price`.
fn server_says(project: &Path) -> String {
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut server(project));
    let (status, _, body) = serve_support::request(port, "GET", "/price", "", &[]).expect("the server answers");
    let _ = child.kill();
    let _ = child.wait();
    format!("{status} {body}")
}

#[test]
fn the_program_and_the_server_each_keep_working_after_the_other_is_built() {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("main.cor"), SHOP).unwrap();

    corvid(project.path(), &["build", "main.cor"]);
    assert_eq!(program_says(project.path()), "12");
    corvid(project.path(), &["build", "main.cor", "--target=server"]);
    assert_eq!(server_says(project.path()), "200 7");
    assert_eq!(program_says(project.path()), "12", "the server build left the program alone");
    corvid(project.path(), &["build", "main.cor"]);
    assert_eq!(server_says(project.path()), "200 7", "the program build left the server alone");
    assert_eq!(program_says(project.path()), "12");
}

#[test]
fn a_server_whose_route_runner_was_replaced_says_to_build_it_again() {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("main.cor"), SHOP).unwrap();
    corvid(project.path(), &["build", "main.cor"]);
    corvid(project.path(), &["build", "main.cor", "--target=server"]);
    // Another build's file where the server's route runner was.
    std::fs::copy(bin(project.path(), "main"), bin(project.path(), "main-routes")).unwrap();
    refuses_another_builds_runner(project.path(), "another build's route runner");
}

/// A server checks that its route runner was built with it, so a runner
/// built for tests beside a plain server, or a plain one beside a server
/// built for tests, never runs: the two would disagree on which test
/// switches they honour, and the server's refusal of a switch is the one
/// an operator reads.
#[test]
fn a_server_refuses_a_route_runner_built_for_something_else() {
    for (first, then) in [(&["--for-tests"][..], &[][..]), (&[][..], &["--for-tests"][..])] {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("main.cor"), SHOP).unwrap();
        let build = |extra: &[&str]| corvid(project.path(), &[&["build", "main.cor", "--target=server"][..], extra].concat());
        build(first);
        let other = project.path().join("other-routes");
        std::fs::copy(bin(project.path(), "main-routes"), &other).unwrap();
        build(then);
        std::fs::copy(&other, bin(project.path(), "main-routes")).unwrap();
        refuses_another_builds_runner(project.path(), &format!("a route runner built with {first:?} beside a server built with {then:?}"));
    }
}

/// Start the built server and hold that it stops at once, saying its
/// route runner is not the one it was built with.
fn refuses_another_builds_runner(project: &Path, what: &str) {
    let mut child = server(project).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    // A server that starts anyway would run until stopped: give it a minute.
    let deadline = Instant::now() + Duration::from_secs(60);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the server started with {what}");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let out = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{what}: {said}");
    assert!(said.contains("are not the ones it was built with, so another build replaced them; build the server again with `corvid build --target server`"), "{what}: {said}");
}
