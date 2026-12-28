//! A built server holds its route runner to the one it was built with on
//! every start of it, not only its own. The server compared the runner's
//! SHA-256 once, before it listened, and then started whatever file was at
//! that path for each request, so a runner replaced while the server ran
//! was run unchecked.

mod serve_support;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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

fn bin(project: &Path, name: &str) -> PathBuf {
    project.join("target").join("bin").join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

/// Put `from` where the runner is, as a deployment does: written beside it,
/// then renamed over it, so a runner still running keeps its own file.
fn replace_runner(project: &Path, from: &Path) {
    let runner = bin(project, "main-routes");
    let staged = runner.with_extension("staged");
    std::fs::copy(from, &staged).unwrap();
    std::fs::rename(&staged, &runner).unwrap();
}

#[test]
fn a_runner_replaced_while_the_server_runs_is_never_started() {
    let project = tempfile::tempdir().unwrap();
    let project = project.path();
    std::fs::write(project.join("main.cor"), SHOP).unwrap();
    corvid(project, &["build", "main.cor", "--target=server"]);
    let checked = project.join("checked-runner");
    std::fs::copy(bin(project, "main-routes"), &checked).unwrap();
    // Another build's program, to stand where the runner was.
    corvid(project, &["build", "main.cor"]);

    let mut server = Command::new(project.join("target").join("server").join(format!("main_server{}", std::env::consts::EXE_SUFFIX)));
    server.env("CORVID_PORT", "0").current_dir(project).stderr(Stdio::piped());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut server);
    let price = || serve_support::request(port, "GET", "/price", "", &[]).expect("the server answers");

    let (status, _, body) = price();
    assert_eq!((status, body.to_string()), (200, "7".to_string()), "the runner it was built with answers");

    replace_runner(project, &bin(project, "main"));
    let (status, _, _) = price();
    assert_eq!(status, 500, "a replaced runner is refused, not run");
    let (status, _, _) = price();
    assert_eq!(status, 500, "and stays refused while it stays replaced");

    // The same bytes put back, as a new file: the server checks them again
    // and runs them.
    replace_runner(project, &checked);
    let (status, _, body) = price();
    assert_eq!((status, body.to_string()), (200, "7".to_string()), "the runner it was built with, put back, answers again");

    let _ = child.kill();
    let out = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.contains("this server cannot run its handlers: the handlers at")
            && said.contains("are not the ones it was built with, so another build replaced them; build the server again with `corvid build --target server` and start it again"),
        "the log says why: {said}"
    );
}
