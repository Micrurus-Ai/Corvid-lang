//! A test switch (`CORVID_TEST_MOCK_LLM`, `CORVID_TEST_MOCK_TOOLS`,
//! `CORVID_TEST_MOCK_INT_TOOLS`, `CORVID_APPROVE_AUTO`) is honoured only by
//! a run that was made for tests, and a run that honours one says so as it
//! starts (readiness item 633,
//! `docs/proposals/test-switches-work-only-in-a-test-build.md`).
//!
//! Before, `corvid serve` and a jobs worker read the model and tool
//! stand-ins from whatever environment they were started in, and said
//! nothing: a deployment that copied its settings from a CI job answered
//! every model call from a stand-in.
//!
//! The tests above the last one hold the commands that run a program on
//! the interpreter. The last holds both engines: a built program, library
//! and server decide from the mark their build put in them.

mod serve_support;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const MODEL: &str = "CORVID_TEST_MOCK_LLM";
const TOOLS: &str = "CORVID_TEST_MOCK_TOOLS";
const NUMBERS: &str = "CORVID_TEST_MOCK_INT_TOOLS";
const APPROVE: &str = "CORVID_APPROVE_AUTO";

/// Every switch, with a value that turns it on.
const SWITCHES: [(&str, &str); 4] = [(MODEL, "1"), (TOOLS, r#"{"double_int": 35}"#), (NUMBERS, "double_int:35"), (APPROVE, "1")];

/// What every start line begins with.
const LINE: &str = "corvid: test switches are on: ";

/// A program with a prompt and a tool, and a server that asks the prompt.
const PROGRAM: &str = r#"traces: none

tool double_int(n: Int) -> Int

prompt classify(message: String) -> Int:
    "Classify: {message}"

agent main() -> Int:
    return double_int(5) + classify("hello")

server app:
    route GET "/label" -> json Int:
        return classify("hello")
"#;

/// A program whose `main` asks for an approval at the terminal.
const APPROVES: &str = r#"tool double_int(n: Int) -> Int dangerous

agent main() -> Int:
    approve DoubleInt(5)
    return double_int(5)
"#;

/// An action for `corvid act`. An action that can reach an `approve` must
/// require a signed-in caller, whom `corvid act` cannot be here, so this
/// one asks for no approval: the variable is refused before it runs all
/// the same.
const ACTION: &str = r#"action double(n: Int) -> Int requires anyone:
    return n + n
"#;

/// A job to run.
const JOB: &str = "agent digest(text: String) -> String:\n    return text\n";

/// A check that asks a prompt, and one that reaches an approval it does
/// not declare.
const CHECKS: &str = r#"tool issue_refund(id: String) -> String dangerous

prompt classify(message: String) -> Int:
    "Classify: {message}"

agent refund(id: String) -> String:
    approve IssueRefund(id)
    return issue_refund(id)

mock issue_refund(id: String) -> String:
    return "refunded " + id

agent label() -> Int:
    return classify("hello")

test the_stand_in_answers:
    assert label() == 7
"#;

const UNDECLARED: &str = r#"
test refund_is_paid:
    result = refund("o1")
    assert result == "refunded o1"
"#;

/// What the model stand-in answers `classify`.
const REPLIES: (&str, &str) = ("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"classify": 7}"#);

fn project(file: &str, source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(file), source).unwrap();
    dir
}

/// `corvid` in `dir`, with no test switch and no model setting inherited
/// from the machine the tests run on, and nobody at its terminal.
fn corvid(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir).stdin(Stdio::null());
    for (name, _) in SWITCHES {
        command.env_remove(name);
    }
    for name in ["CORVID_ANSWERS", "ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY"] {
        command.env_remove(name);
    }
    command.env("CORVID_MODEL", "mock-1");
    command
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

/// Who reads a switch, as each kind of run that refuses one says it.
const A_PROGRAM: &str = "only a program built for tests reads it";
const A_SERVER: &str = "only a server started for tests reads it";
const A_WORKER: &str = "only a worker started for tests reads it";
const A_RUN: &str = "only a run started for tests reads it";
const A_REPLAY: &str = "a replay never reads it";

/// The sentence that refuses `switch` in a run that says `who_reads`, as
/// far as "Remove the setting".
fn refusal_of(switch: &str, who_reads: &str) -> String {
    let does = match switch {
        MODEL => "It makes a stand-in answer every model call",
        TOOLS => "It makes the tools it names answer from a list",
        NUMBERS => "It makes the tools it names return a fixed number",
        APPROVE => "It answers yes to every approval asked at the terminal",
        other => panic!("{other} is not a test switch"),
    };
    format!("`{switch}` is set. {does}, and {who_reads}. Remove the setting")
}

/// The lines of `said` that are the start line.
fn start_lines(said: &str) -> Vec<&str> {
    said.lines().filter(|line| line.starts_with(LINE)).collect()
}

/// Start `command`, a server, ask it `GET /label`, stop it, and give the
/// answer's status and body with what the server said on standard error.
fn serve_and_ask(command: &mut Command, dir: &Path) -> (u16, serde_json::Value, String) {
    let log = dir.join("serve-stderr.log");
    command.stderr(Stdio::from(std::fs::File::create(&log).unwrap()));
    let (mut child, port) = serve_support::serve_on_its_own_port(command);
    let answer = serve_support::request(port, "GET", "/label", "", &[]);
    let _ = child.kill();
    let _ = child.wait();
    let (status, _, body) = answer.expect("the server answers");
    (status, body, std::fs::read_to_string(&log).unwrap())
}

/// Run `command`, which must end by itself: a server that refuses to
/// start. One that starts instead is stopped after a minute and the test
/// fails saying so, instead of waiting on it for ever.
fn ends(command: &mut Command, dir: &Path) -> Output {
    let (said, errors) = (dir.join("ends-stdout.log"), dir.join("ends-stderr.log"));
    let mut child = command
        .stdout(Stdio::from(std::fs::File::create(&said).unwrap()))
        .stderr(Stdio::from(std::fs::File::create(&errors).unwrap()))
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > std::time::Duration::from_secs(60) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("it started and did not refuse: {}{}", std::fs::read_to_string(&said).unwrap(), std::fs::read_to_string(&errors).unwrap());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    Output { status, stdout: std::fs::read(&said).unwrap(), stderr: std::fs::read(&errors).unwrap() }
}

fn corvid_serve(dir: &Path, for_tests: bool) -> Command {
    let mut command = corvid(dir);
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]);
    if for_tests {
        command.arg("--for-tests");
    }
    command
}

#[test]
fn corvid_serve_refuses_to_start_with_a_test_switch_set_and_names_it() {
    let dir = project("main.cor", PROGRAM);
    for (switch, value) in SWITCHES {
        let refused = ends(corvid_serve(dir.path(), false).env(switch, value), dir.path());
        let said = err(&refused);
        assert_eq!(refused.status.code(), Some(1), "{switch}: {said}");
        assert!(said.contains("error: this server cannot start with a test switch set:\n"), "{switch}: {said}");
        assert!(said.contains(&format!("  {}, or start with `corvid serve --for-tests`.\n", refusal_of(switch, A_SERVER))), "{switch}: {said}");
        if value.len() > 1 {
            assert!(!said.contains(value), "{switch}: a refusal never shows the value: {said}");
        }
        assert!(!out(&refused).contains("listening"), "{switch}: it does not listen: {}", out(&refused));
        assert!(start_lines(&said).is_empty(), "{switch}: {said}");
    }
    // Every switch that is set is named, in one refusal.
    let mut all = corvid_serve(dir.path(), false);
    all.envs(SWITCHES);
    let said = err(&ends(&mut all, dir.path()));
    for (switch, _) in SWITCHES {
        assert!(said.contains(&refusal_of(switch, A_SERVER)), "{switch}: {said}");
    }
}

#[test]
fn corvid_serve_for_tests_honours_a_switch_and_says_so_once() {
    let dir = project("main.cor", PROGRAM);
    let (status, body, said) = serve_and_ask(corvid_serve(dir.path(), true).env(MODEL, "1").env(REPLIES.0, REPLIES.1), dir.path());
    assert_eq!((status, &body), (200, &serde_json::json!(7)), "the stand-in answers: {said}");
    assert_eq!(start_lines(&said), ["corvid: test switches are on: CORVID_TEST_MOCK_LLM (a stand-in answers every model call). Not for production."], "{said}");
}

#[test]
fn a_server_with_no_switch_set_says_no_line_with_the_flag_or_without() {
    let dir = project("main.cor", PROGRAM);
    for for_tests in [false, true] {
        let log = dir.path().join("stderr.log");
        let mut command = corvid_serve(dir.path(), for_tests);
        command.stderr(Stdio::from(std::fs::File::create(&log).unwrap()));
        let (mut child, _port) = serve_support::serve_on_its_own_port(&mut command);
        let _ = child.kill();
        let _ = child.wait();
        let said = std::fs::read_to_string(&log).unwrap();
        assert!(!said.contains("test switch"), "--for-tests {for_tests}: {said}");
    }
    // A switch that is off is not set.
    let log = dir.path().join("off.log");
    let mut off = corvid_serve(dir.path(), false);
    off.env(MODEL, "0").env(APPROVE, "0").stderr(Stdio::from(std::fs::File::create(&log).unwrap()));
    let (mut child, _port) = serve_support::serve_on_its_own_port(&mut off);
    let _ = child.kill();
    let _ = child.wait();
    assert!(!std::fs::read_to_string(&log).unwrap().contains("test switch"));
}

#[test]
fn corvid_run_honours_a_stand_in_and_says_the_line() {
    let dir = project("main.cor", PROGRAM);
    for (tools, value, named) in [
        (TOOLS, r#"{"double_int": 35}"#, "CORVID_TEST_MOCK_TOOLS (the tools it names answer from a list)"),
        (NUMBERS, "double_int:35", "CORVID_TEST_MOCK_INT_TOOLS (the tools it names return a fixed number)"),
    ] {
        let ran = corvid(dir.path()).args(["run", "--target", "interp", "main.cor"]).env(MODEL, "1").env(REPLIES.0, REPLIES.1).env(tools, value).output().unwrap();
        let said = err(&ran);
        assert_eq!((ran.status.code(), out(&ran).as_str()), (Some(0), "42"), "{tools}: {said}");
        assert_eq!(
            start_lines(&said),
            [format!("corvid: test switches are on: CORVID_TEST_MOCK_LLM (a stand-in answers every model call), {named}. Not for production.")],
            "{tools}: {said}"
        );
    }
}

#[test]
fn corvid_run_approves_from_the_environment_only_when_asked_for_a_test_run() {
    let dir = project("main.cor", APPROVES);
    let run = |flags: &[&str], approve: bool| {
        let mut command = corvid(dir.path());
        command.arg("run").args(flags).args(["--target", "interp", "main.cor"]).env(NUMBERS, "double_int:10");
        if approve {
            command.env(APPROVE, "1");
        }
        command.output().unwrap()
    };

    // The variable alone refuses the run, before anything starts.
    let refused = run(&[], true);
    let said = err(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(said.contains("error: this program cannot start with a test switch set:\n"), "{said}");
    assert!(said.contains(&format!("  {}, or start with `corvid run --for-tests`.\n", refusal_of(APPROVE, A_RUN))), "{said}");
    assert_eq!(out(&refused), "", "nothing ran: {said}");
    assert!(start_lines(&said).is_empty(), "{said}");

    // With the flag, the approval is answered yes and the line says so.
    let approved = run(&["--for-tests"], true);
    let said = err(&approved);
    assert_eq!((approved.status.code(), out(&approved).as_str()), (Some(0), "10"), "{said}");
    assert_eq!(
        start_lines(&said),
        ["corvid: test switches are on: CORVID_TEST_MOCK_INT_TOOLS (the tools it names return a fixed number), CORVID_APPROVE_AUTO (every approval asked at the terminal is answered yes). Not for production."],
        "{said}"
    );

    // The flag alone approves nothing: the terminal is asked, and nobody
    // is there.
    let asked = run(&["--for-tests"], false);
    assert_ne!(out(&asked), "10", "{}", err(&asked));
    assert!(!err(&asked).contains(APPROVE), "{}", err(&asked));
}

#[test]
fn corvid_act_refuses_the_approval_switch_unless_asked_for_a_test_run() {
    let dir = project("main.cor", ACTION);
    let act = |flags: &[&str]| {
        corvid(dir.path()).args(["act", "--file", "main.cor"]).args(flags).args(["double", "--n", "5"]).env(APPROVE, "1").output().unwrap()
    };
    let refused = act(&[]);
    let said = err(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(said.contains("error: this program cannot start with a test switch set:\n"), "{said}");
    assert!(said.contains(&format!("  {}, or start with `corvid act --for-tests`.\n", refusal_of(APPROVE, A_RUN))), "{said}");
    assert_eq!(out(&refused), "", "{said}");

    let approved = act(&["--for-tests"]);
    let said = err(&approved);
    assert_eq!((approved.status.code(), out(&approved).as_str()), (Some(0), "10"), "{said}");
    assert_eq!(start_lines(&said).len(), 1, "{said}");
    assert!(said.contains("CORVID_APPROVE_AUTO (every approval asked at the terminal is answered yes)"), "{said}");
}

#[test]
fn corvid_test_honours_the_stand_in_without_the_line_and_never_reads_the_approval() {
    let dir = project("checks.cor", CHECKS);
    let passed = corvid(dir.path()).args(["test", "checks.cor"]).env(MODEL, "1").env(REPLIES.0, REPLIES.1).env(APPROVE, "1").output().unwrap();
    let said = format!("{}{}", out(&passed), err(&passed));
    assert!(passed.status.success(), "{said}");
    assert!(!said.contains("test switch"), "`corvid test` says no line and refuses nothing: {said}");

    // The variable approves nothing in a check: its source declares that.
    std::fs::write(dir.path().join("checks.cor"), format!("{CHECKS}{UNDECLARED}")).unwrap();
    let undeclared = corvid(dir.path()).args(["test", "checks.cor"]).env(MODEL, "1").env(REPLIES.0, REPLIES.1).env(APPROVE, "1").output().unwrap();
    let said = format!("{}{}", out(&undeclared), err(&undeclared));
    assert!(!undeclared.status.success(), "{said}");
    assert!(said.contains("approvals: approve all"), "{said}");
    assert!(!said.contains("test switch"), "{said}");
}

#[test]
fn a_jobs_worker_refuses_to_start_with_a_test_switch_set_unless_it_is_for_tests() {
    let dir = project("app.cor", JOB);
    let work = |for_tests: bool| {
        let mut command = corvid(dir.path());
        command.args(["jobs", "run", "--state", "jobs.sqlite", "--source", "app.cor", "--workers", "1", "--max-runtime-ms", "500"]);
        if for_tests {
            command.arg("--for-tests");
        }
        command.env(MODEL, "1").env(APPROVE, "1").output().unwrap()
    };
    let refused = work(false);
    let said = err(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(said.contains("error: this worker cannot start with a test switch set:\n"), "{said}");
    for switch in [MODEL, APPROVE] {
        assert!(said.contains(&format!("  {}, or start with `corvid jobs run --for-tests`.\n", refusal_of(switch, A_WORKER))), "{switch}: {said}");
    }

    let started = work(true);
    let said = err(&started);
    assert!(started.status.success(), "{said}");
    assert_eq!(start_lines(&said).len(), 1, "{said}");
}

#[test]
fn a_replay_never_approves_from_the_environment() {
    let dir = project("main.cor", "agent main() -> Int:\n    return 7\n");
    let ran = corvid(dir.path()).args(["run", "--target", "interp", "main.cor"]).output().unwrap();
    assert!(ran.status.success(), "{}", err(&ran));
    let trace: PathBuf = std::fs::read_dir(dir.path().join("target").join("trace"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|extension| extension == "jsonl"))
        .expect("the run wrote a trace");
    let replay = |approve: bool| {
        let mut command = corvid(dir.path());
        command.arg("replay").arg(&trace).args(["--source", "main.cor"]);
        if approve {
            command.env(APPROVE, "1");
        }
        command.output().unwrap()
    };
    let plain = replay(false);
    assert!(plain.status.success(), "{}{}", out(&plain), err(&plain));

    let refused = replay(true);
    let said = err(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(said.contains("this program cannot start with a test switch set:\n"), "{said}");
    assert!(said.contains(&format!("  {}.", refusal_of(APPROVE, A_REPLAY))), "a replay has no test form, so the line ends there: {said}");
}

#[test]
fn corvid_doctor_names_a_test_switch_that_is_on_and_never_its_value() {
    let dir = tempfile::tempdir().unwrap();
    let checked = corvid(dir.path()).arg("doctor").env(TOOLS, r#"{"double_int": "a-secret-answer"}"#).output().unwrap();
    let said = out(&checked);
    assert!(said.contains(".. CORVID_TEST_MOCK_TOOLS is set, a test switch. It makes the tools it names answer from a list."), "{said}");
    assert!(!said.contains("a-secret-answer"), "{said}");
    assert!(!said.contains(MODEL), "a switch that is not set is not named: {said}");
}

/// A built program made with `corvid build`, for tests or not.
fn built_program(dir: &Path, file: &str, for_tests: bool) -> PathBuf {
    let mut build = if for_tests {
        corvid_test_paths::corvid_build_for_tests(env!("CARGO_BIN_EXE_corvid"))
    } else {
        let mut plain = Command::new(env!("CARGO_BIN_EXE_corvid"));
        plain.arg("build");
        plain
    };
    // The program's tool is linked in, as a project's own tools are: a
    // stand-in answers in its place only in a build for tests.
    let tools = corvid_test_paths::linked_test_tools_staticlib();
    let built = build.arg(file).arg("--with-tools-lib").arg(&tools).current_dir(dir).env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib()).output().unwrap();
    assert!(built.status.success(), "{}{}", out(&built), err(&built));
    let stem = Path::new(file).file_stem().unwrap().to_str().unwrap();
    dir.join("target").join("bin").join(format!("{stem}{}", if cfg!(windows) { ".exe" } else { "" }))
}

/// A built server made with `corvid build --target=server`, not for tests.
fn plain_built_server(dir: &Path) -> Command {
    built_server(dir, false)
}

/// The built server of `main.cor`, made for tests or not, with the
/// program's tool linked in as a project's own tools are.
fn built_server(dir: &Path, for_tests: bool) -> Command {
    let mut build = if for_tests {
        corvid_test_paths::corvid_build_for_tests(env!("CARGO_BIN_EXE_corvid"))
    } else {
        let mut plain = Command::new(env!("CARGO_BIN_EXE_corvid"));
        plain.arg("build");
        plain
    };
    let built = build
        .args(["main.cor", "--target=server", "--with-tools-lib"])
        .arg(corvid_test_paths::linked_test_tools_staticlib())
        .current_dir(dir)
        .env("CORVID_SERVER_BUILD_CACHE", serve_support::shared_server_build_folder())
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
        .output()
        .unwrap();
    assert!(built.status.success(), "{}{}", out(&built), err(&built));
    let mut command = Command::new(dir.join("target").join("server").join(format!("main_server{}", if cfg!(windows) { ".exe" } else { "" })));
    command.env("CORVID_PORT", "0").current_dir(dir);
    command
}

/// Both engines. For each switch: a plain build and a plain `corvid
/// serve` refuse with the same sentences and both exit 1; a test build
/// and `corvid serve --for-tests` give the same answers and the same
/// line; `corvid run` with a stand-in gives the same answers and the same
/// line on each engine; `corvid run` with `CORVID_APPROVE_AUTO` refuses on
/// each engine without `--for-tests` and approves with it; and with no
/// switch set, nobody prints the line.
#[test]
fn a_test_switch_is_honoured_only_in_a_run_made_for_tests() {
    let dir = project("main.cor", PROGRAM);
    std::fs::write(dir.path().join("refund.cor"), APPROVES).unwrap();
    let plain_program = built_program(dir.path(), "main.cor", false);

    // 1. Not made for tests: each refuses, in the same sentences, with 1.
    for (switch, value) in SWITCHES {
        let program = Command::new(&plain_program).current_dir(dir.path()).stdin(Stdio::null()).env(switch, value).output().unwrap();
        let served = ends(corvid_serve(dir.path(), false).env(switch, value), dir.path());
        let built_server = ends(plain_built_server(dir.path()).env(switch, value).stdin(Stdio::null()), dir.path());
        for (who, refused, opens, who_reads, instead) in [
            ("a built program", &program, "corvid: this program cannot start with a test switch set:\n", A_PROGRAM, "build with `corvid build --for-tests`"),
            ("corvid serve", &served, "this server cannot start with a test switch set:\n", A_SERVER, "start with `corvid serve --for-tests`"),
            ("a built server", &built_server, "this server cannot start with a test switch set:\n", A_PROGRAM, "build with `corvid build --for-tests`"),
        ] {
            let said = err(refused);
            assert_eq!(refused.status.code(), Some(1), "{who}, {switch}: {said}");
            assert!(said.contains(opens), "{who}, {switch}: {said}");
            assert!(said.contains(&format!("  {}, or {instead}.\n", refusal_of(switch, who_reads))), "{who}, {switch}: {said}");
        }
    }

    // 2. Made for tests: the same answer and the same line.
    // A built program or server names its model as `corvid` above does.
    let model = [(MODEL, "1"), REPLIES, ("CORVID_MODEL", "mock-1")];
    let (served_status, served_body, served_said) = serve_and_ask(corvid_serve(dir.path(), true).envs(model), dir.path());
    let (built_status, built_body, built_said) = serve_and_ask(built_server(dir.path(), true).envs(model), dir.path());
    assert_eq!((served_status, &served_body), (200, &serde_json::json!(7)), "{served_said}");
    assert_eq!((built_status, &built_body), (served_status, &served_body), "{built_said}");
    assert_eq!(start_lines(&built_said), start_lines(&served_said), "the built server: {built_said}\ncorvid serve: {served_said}");
    assert_eq!(start_lines(&served_said).len(), 1, "{served_said}");

    let test_program = built_program(dir.path(), "main.cor", true);
    let stand_ins = [(MODEL, "1"), REPLIES, (NUMBERS, "double_int:35"), ("CORVID_MODEL", "mock-1")];
    let program = Command::new(&test_program).current_dir(dir.path()).stdin(Stdio::null()).envs(stand_ins).output().unwrap();
    assert_eq!((program.status.code(), out(&program).as_str()), (Some(0), "42"), "{}", err(&program));
    assert_eq!(start_lines(&err(&program)).len(), 1, "{}", err(&program));

    // 3. `corvid run` with a stand-in: the same answer and line on each
    //    engine. 4. With the approval: refused without the flag, approved
    //    with it. 5. With no switch: no line.
    for target in ["interp", "native"] {
        let run = |file: &str, flags: &[&str], envs: &[(&str, &str)]| {
            let mut command = corvid(dir.path());
            command.arg("run").args(flags).args(["--target", target]);
            // Native code links the program's tools, as a build does; a
            // stand-in answers a tool only once it is linked.
            if target == "native" {
                command.arg("--with-tools-lib").arg(corvid_test_paths::linked_test_tools_staticlib());
            }
            command.arg(file).envs(envs.iter().copied());
            command.env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib());
            command.output().unwrap()
        };
        let ran = run("main.cor", &[], &stand_ins);
        assert_eq!((ran.status.code(), out(&ran).as_str()), (Some(0), "42"), "{target}: {}", err(&ran));
        assert_eq!(start_lines(&err(&ran)), start_lines(&err(&program)), "{target}: {}", err(&ran));

        let approval = [(NUMBERS, "double_int:10"), (APPROVE, "1")];
        let refused = run("refund.cor", &[], &approval);
        assert_eq!(refused.status.code(), Some(1), "{target}: {}", err(&refused));
        assert!(err(&refused).contains(&format!("  {}, or start with `corvid run --for-tests`.\n", refusal_of(APPROVE, A_RUN))), "{target}: {}", err(&refused));
        let approved = run("refund.cor", &["--for-tests"], &approval);
        assert_eq!((approved.status.code(), out(&approved).as_str()), (Some(0), "10"), "{target}: {}", err(&approved));
        assert_eq!(start_lines(&err(&approved)).len(), 1, "{target}: {}", err(&approved));

        let quiet = run("refund.cor", &[], &[(NUMBERS, "")]);
        assert!(start_lines(&err(&quiet)).is_empty(), "{target}: {}", err(&quiet));
    }
    let quiet = Command::new(&test_program).current_dir(dir.path()).stdin(Stdio::null()).output().unwrap();
    assert!(start_lines(&err(&quiet)).is_empty(), "{}", err(&quiet));
}
