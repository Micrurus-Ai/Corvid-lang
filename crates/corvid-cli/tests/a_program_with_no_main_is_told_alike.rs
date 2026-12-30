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

const SERVER: &str = "calc doubled(n: Int) -> Int:\n    return n + n\n\naction add_one(n: Int) -> Int requires anyone:\n    return doubled(n)\n\nagent greet() -> String:\n    return \"hi\"\n\nagent other() -> Int:\n    return doubled(2)\n\ntraces: none\n\nserver shop:\n    timeout: 30s\n\n    route GET \"/hi\" -> json String:\n        return greet()\n";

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

/// What `corvid run --target <target> <file>` printed and said, with its
/// status, for a program of several files written to a folder.
fn ran(files: &[(&str, &str)], file: &str, target: &str) -> (Option<i32>, String, String) {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["run", "--target", target, file]).current_dir(dir.path()).output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr).lines().filter(|line| !line.starts_with('↻')).collect::<Vec<_>>().join("\n");
    (output.status.code(), String::from_utf8_lossy(&output.stdout).trim().to_string(), said)
}

/// A program starts with its only agent, as only agents are counted: a
/// calc beside it, or an imported module's agents, are not a second
/// agent. Before, each made the program "several agents and none named
/// `main`", and a file whose only declaration was a calc was started with
/// the calc (readiness 446). Both engines alike.
#[test]
fn a_program_starts_with_its_only_agent_on_both_engines() {
    let with_a_calc = "calc doubled(n: Int) -> Int:\n    return n + n\n\nagent answer() -> Int:\n    return doubled(21)\n";
    let helpers = "public agent tripled(n: Int) -> Int:\n    return n + n + n\n\npublic agent halved(n: Int) -> Int:\n    return n / 2\n";
    let importing = "import \"./helpers\" as h\n\nagent answer() -> Int:\n    return h.tripled(14)\n";
    let only_a_calc = "calc doubled(n: Int) -> Int:\n    return n + n\n";
    for target in ["interp", "native"] {
        assert_eq!(ran(&[("shop.cor", with_a_calc)], "shop.cor", target), (Some(0), "42".into(), String::new()), "{target}");
        assert_eq!(ran(&[("helpers.cor", helpers), ("shop.cor", importing)], "shop.cor", target), (Some(0), "42".into(), String::new()), "{target}");
        assert_eq!(
            ran(&[("shop.cor", only_a_calc)], "shop.cor", target),
            (Some(1), String::new(), "error: this program has no agent of its own for `corvid run` to start with; write an agent named `main`".into()),
            "{target}"
        );
    }
}
