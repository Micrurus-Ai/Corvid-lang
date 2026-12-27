//! A program with no agent to start with is told so in one sentence by
//! `corvid run` on either engine, and in the matching sentence by a plain
//! `corvid build`. A program a server serves is given the command that
//! serves or builds it; the list of agents holds agents only. Before, plain
//! `corvid run` printed the build's sentence behind "native codegen failed",
//! `--target interp` told the reader to use an `--agent` flag `corvid run`
//! does not have, and both listed calcs and actions as agents (readiness
//! 701).

use std::path::Path;
use std::process::Command;

const SERVER: &str = "calc doubled(n: Int) -> Int:\n    return n + n\n\naction add_one(n: Int) -> Int requires anyone:\n    return doubled(n)\n\nagent greet() -> String:\n    return \"hi\"\n\nagent other() -> Int:\n    return doubled(2)\n\ntraces: none\n\nserver shop:\n    route GET \"/hi\" -> json String:\n        return greet()\n";

const SEVERAL: &str = "calc doubled(n: Int) -> Int:\n    return n + n\n\nagent first() -> Int:\n    return doubled(1)\n\nagent second() -> Int:\n    return doubled(2)\n";

/// The status and what was said on standard error by `corvid <args>`.
fn said(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap();
    (output.status.code(), String::from_utf8_lossy(&output.stderr).trim().to_string())
}

/// `corvid run`, with each `--target`, says `run`; `corvid build` says `build`.
fn told(program: &str, run: &str, build: &str) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("shop.cor"), program).unwrap();
    for target in [&[][..], &["--target", "interp"][..], &["--target", "native"][..]] {
        let mut args = vec!["run"];
        args.extend_from_slice(target);
        args.push("shop.cor");
        assert_eq!(said(dir.path(), &args), (Some(1), format!("error: {run}")), "corvid {}", args.join(" "));
    }
    // A refused program exits 1 from a build, as from a run (readiness 448).
    let (status, building) = said(dir.path(), &["build", "shop.cor"]);
    assert_eq!(status, Some(1));
    assert!(building.ends_with(build), "corvid build said:\n{building}");
}

#[test]
fn a_server_program_with_no_main_is_given_the_command_that_serves_it() {
    told(
        SERVER,
        "this program declares a server. Serve it with:\n    corvid serve shop.cor\n`corvid run` starts with an agent named `main`, and this program has none. Its agents: greet, other",
        "this program declares a server. Build the server with:\n    corvid build shop.cor --target server\nA plain `corvid build` makes a program that starts with an agent named `main`, and this program has none. Its agents: greet, other",
    );
}

#[test]
fn a_program_with_several_agents_and_no_main_is_told_to_name_one() {
    told(
        SEVERAL,
        "this program has several agents and none is named `main`, so `corvid run` has no agent to start with. Name one of them `main`. Its agents: first, second",
        "this program has several agents and none is named `main`, so a built program has no agent to start with. Name one of them `main`. Its agents: first, second",
    );
}
