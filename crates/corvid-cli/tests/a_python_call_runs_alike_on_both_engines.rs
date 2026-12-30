//! One program that calls Python, run four ways: `corvid run` (the
//! interpreter), the binary `corvid build` makes, `corvid serve`, and the
//! server `corvid build --target=server` makes. It calls a function in the
//! project's own Python file, which raises an exception the program holds
//! as an `Err`, and a function of Python's standard library, with a typed
//! answer. Each way gives the same value, refuses to start in the same words
//! when a module is missing, and records the same Python calls; each
//! engine's recording replays with the Python files gone and Python hidden
//! (`docs/proposals/python-in-a-built-program.md`, slice 3).
//!
//! The built binary and server find the plugin and the project's file only
//! where `corvid build` placed them: `CORVID_PYTHON_PLUGIN` is removed, and
//! the program runs from a folder the project is not in.

mod serve_support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const PROGRAM: &str = r#"import python "./python/forecast" as forecast effects: pure:
    fn next_week(sales: List<Float>) -> Result<Plan, String>

import python "statistics" as stats effects: pure:
    fn median(values: List<Float>) -> Float

type Plan:
    loaves: Int
    low: Int
    high: Int

type Week:
    sales: List<Float>

agent plan_baking(week: Week) -> Result<Plan, String>:
    return forecast.next_week(week.sales)

agent typical_day(week: Week) -> Float:
    return stats.median(week.sales)

agent described(sales: List<Float>) -> String:
    return match plan_baking(Week(sales)):
        Ok(plan) -> "plan " + plan.loaves.to_string() + " (" + plan.low.to_string() + " to " + plan.high.to_string() + ")"
        Err(problem) -> "no plan: " + problem

agent main() -> String:
    week = [10.0, 12.0, 11.0, 13.0, 9.0, 14.0, 12.0]
    return described(week) + "; " + described([1.0, 2.0, 3.0]) + "; median " + typical_day(Week(week)).to_string()

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server bakery:
    route POST "/plan" body Week -> json Result<Plan, String>:
        return plan_baking(body)

    route POST "/typical" body Week -> json Float:
        return typical_day(body)
"#;

/// The project's own Python file: it imports a module of Python's own, and
/// raises when it is given too few days.
const FORECAST: &str = "import statistics\n\n\ndef next_week(sales):\n    if len(sales) < 7:\n        raise ValueError(f\"need at least 7 days of sales, got {len(sales)}\")\n    expected = statistics.fmean(sales[-28:]) * 7\n    return {\"loaves\": round(expected), \"low\": round(expected * 0.9), \"high\": round(expected * 1.1)}\n";

const WEEK: &str = r#"{"sales": [10.0, 12.0, 11.0, 13.0, 9.0, 14.0, 12.0]}"#;
const SHORT_WEEK: &str = r#"{"sales": [1.0, 2.0, 3.0]}"#;

/// What every way answers `main` with.
const ANSWER: &str = "plan 81 (73 to 89); no plan: ValueError: need at least 7 days of sales, got 3; median 12.0";

fn project(program: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.cor"), program).unwrap();
    fs::create_dir_all(dir.path().join("python")).unwrap();
    fs::write(dir.path().join("python/forecast.py"), FORECAST).unwrap();
    fs::write(dir.path().join("corvid.toml"), "[python]\nlibrary = \"found\"\n").unwrap();
    dir
}

/// `corvid` in `dir`, with no Python path, plugin or library named by the
/// environment: each way finds them as a user's would.
fn corvid(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(dir).stdin(Stdio::null());
    without_named_python(&mut command);
    command
}

fn without_named_python(command: &mut Command) {
    for name in ["PYTHONPATH", "CORVID_PYTHON_PLUGIN", "CORVID_PYTHON_LIBRARY", "CORVID_TRACE_PATH", "CORVID_REPLAY_TRACE_PATH"] {
        command.env_remove(name);
    }
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn binary(dir: &Path) -> PathBuf {
    dir.join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" })
}

/// Build the program as a binary, and say what the build printed.
fn build(dir: &Path) -> String {
    let built = corvid(dir, &["build", "main.cor"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").output().unwrap();
    assert!(built.status.success(), "build: {}", said(&built));
    said(&built)
}

/// The built binary, started from a folder the project is not in.
fn run_built(dir: &Path, traces: &Path) -> Output {
    let elsewhere = tempfile::tempdir().unwrap();
    let mut command = Command::new(binary(dir));
    command.current_dir(elsewhere.path()).stdin(Stdio::null()).env("CORVID_TEST_TRACE_DIR", traces);
    without_named_python(&mut command);
    command.output().unwrap()
}

/// The newest recording in `folder`.
fn recording(folder: &Path) -> PathBuf {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jsonl"))
        .collect();
    found.sort_by_key(|path| fs::metadata(path).and_then(|meta| meta.modified()).unwrap());
    found.pop().expect("a recording")
}

/// The Python calls a recording holds, in order: each call with its
/// arguments and each answer, without what differs between two runs.
fn python_calls(recording: &Path) -> Vec<serde_json::Value> {
    let text = fs::read_to_string(recording).unwrap();
    text.lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|event| event["tool"].as_str().is_some_and(|tool| tool.starts_with("python:")))
        .filter(|event| matches!(event["kind"].as_str(), Some("tool_call" | "tool_result")))
        .map(|event| serde_json::json!({ "kind": event["kind"], "tool": event["tool"], "args": event["args"], "result": event["result"] }))
        .collect()
}

/// The words after "cannot start: " on a refused start's error stream.
fn refusal(output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let (_, why) = stderr.split_once("cannot start: ").unwrap_or_else(|| panic!("a refusal to start: {}", said(output)));
    why.trim().to_string()
}

/// Hide Python from a replay: no project file, no placed plugin, and a
/// Python library that is not there.
fn hide_python(dir: &Path, command: &mut Command) {
    let _ = fs::remove_file(dir.join("python/forecast.py"));
    let _ = fs::remove_file(dir.join("target/bin/python/forecast.py"));
    let _ = fs::remove_dir_all(dir.join("target/lib"));
    command.env("CORVID_PYTHON_LIBRARY", dir.join("no-python-here.so")).env("CORVID_PYTHON_PLUGIN", dir.join("no-plugin-here"));
}

/// `corvid run` and the built binary give the same answer and record the
/// same Python calls, and each one's recording replays with Python hidden.
#[test]
fn a_program_and_its_built_binary_answer_alike_and_replay_without_python() {
    let dir = project(PROGRAM);
    let root = dir.path();

    let interpreted = corvid(root, &["run", "main.cor", "--target", "interp"]).output().unwrap();
    assert!(interpreted.status.success(), "{}", said(&interpreted));
    assert_eq!(String::from_utf8_lossy(&interpreted.stdout).trim(), ANSWER, "{}", said(&interpreted));
    let interpreter_recording = recording(&root.join("target/trace"));

    let printed = build(root);
    assert!(printed.contains("placed Python file `") && printed.contains("forecast.py` beside the binary"), "{printed}");
    assert!(printed.contains("placed the Python plugin `"), "{printed}");
    assert!(printed.contains("the installed module `statistics`"), "the needs list: {printed}");
    let traces = tempfile::tempdir().unwrap();
    let native = run_built(root, traces.path());
    assert!(native.status.success(), "{}", said(&native));
    assert_eq!(String::from_utf8_lossy(&native.stdout).trim(), ANSWER, "{}", said(&native));
    assert!(String::from_utf8_lossy(&native.stderr).trim().is_empty(), "nothing on the error stream: {}", said(&native));
    let native_recording = recording(traces.path());

    let recorded = python_calls(&interpreter_recording);
    assert_eq!(python_calls(&native_recording), recorded, "the Python calls recorded: the built binary, then corvid run");
    let tools: Vec<&str> = recorded.iter().filter_map(|event| event["tool"].as_str()).collect();
    assert!(tools.contains(&"python:./python/forecast.next_week") && tools.contains(&"python:statistics.median"), "{tools:?}");

    // Each engine's recording replays with no Python at all.
    let mut replay = corvid(root, &["replay", interpreter_recording.to_str().unwrap()]);
    hide_python(root, &mut replay);
    let replayed = replay.output().unwrap();
    assert!(replayed.status.success() && said(&replayed).contains(ANSWER), "the interpreter's replay: {}", said(&replayed));

    let replays = tempfile::tempdir().unwrap();
    let mut native_replay = Command::new(binary(root));
    native_replay.stdin(Stdio::null()).env("CORVID_TEST_TRACE_DIR", replays.path());
    without_named_python(&mut native_replay);
    native_replay.env("CORVID_REPLAY_TRACE_PATH", &native_recording);
    hide_python(root, &mut native_replay);
    let replayed = native_replay.output().unwrap();
    assert!(replayed.status.success(), "the built binary's replay: {}", said(&replayed));
    assert_eq!(String::from_utf8_lossy(&replayed.stdout).trim(), ANSWER, "{}", said(&replayed));
}

/// The Python `corvid.toml` names is the one both engines open: one that is
/// not there stops each before it does any work, naming it, in the same
/// words.
#[test]
fn a_declared_python_that_is_not_there_stops_both_engines_naming_it() {
    let dir = project(PROGRAM);
    let root = dir.path();
    let missing = root.join("no-python-here").join(if cfg!(windows) { "python3.dll" } else { "libpython3.so" });
    let declared = missing.to_string_lossy().replace('\\', "/");
    fs::write(root.join("corvid.toml"), format!("[python]\nlibrary = \"{declared}\"\n")).unwrap();

    let interpreted = corvid(root, &["run", "main.cor", "--target", "interp"]).output().unwrap();
    assert!(!interpreted.status.success(), "{}", said(&interpreted));
    build(root);
    let traces = tempfile::tempdir().unwrap();
    let native = run_built(root, traces.path());
    assert!(!native.status.success(), "{}", said(&native));
    assert!(String::from_utf8_lossy(&native.stdout).trim().is_empty(), "nothing runs: {}", said(&native));

    let words = refusal(&interpreted);
    assert!(words.contains("`corvid.toml` declares") && words.contains(&declared), "{words}");
    assert_eq!(refusal(&native), words, "the built binary, then corvid run");
}

/// `corvid serve` and the built server answer each route alike: a plan, the
/// `Err` an exception becomes, and a median, and record the same calls.
#[test]
fn a_route_that_calls_python_answers_alike_on_both_servers() {
    let dir = project(PROGRAM);
    let root = dir.path();
    let mut seen = Vec::new();
    for built in [false, true] {
        let traces = tempfile::tempdir().unwrap();
        let mut command = if built {
            let mut command = serve_support::built_server(root);
            without_named_python(&mut command);
            command
        } else {
            corvid(root, &["serve", "main.cor", "--listen", "127.0.0.1:0"])
        };
        command.env("CORVID_TEST_TRACE_DIR", traces.path()).stderr(Stdio::null());
        let (mut server, port) = serve_support::serve_on_its_own_port(&mut command);
        let answers: Vec<_> = [("/plan", WEEK), ("/plan", SHORT_WEEK), ("/typical", WEEK)]
            .into_iter()
            .map(|(path, body)| {
                let (status, headers, answer) = serve_support::request(port, "POST", path, body, &[]).expect("an answer");
                let run = headers.iter().find(|(name, _)| name == "corvid-run").map(|(_, run)| run.clone()).expect("the run that served it");
                (status, answer, run)
            })
            .collect();
        let _ = server.kill();
        let _ = server.wait();
        let calls: Vec<Vec<serde_json::Value>> =
            answers.iter().map(|(_, _, run)| python_calls(&traces.path().join(format!("{run}.jsonl")))).collect();
        seen.push((answers.into_iter().map(|(status, answer, _)| (status, answer)).collect::<Vec<_>>(), calls));
    }
    let (built, served) = (seen.pop().unwrap(), seen.pop().unwrap());
    assert_eq!(built.0, served.0, "each route's status and body: the built server, then corvid serve");
    assert_eq!(built.1, served.1, "each request's Python calls: the built server, then corvid serve");

    assert_eq!(served.0[0], (200, serde_json::json!({"tag": "ok", "ok": {"loaves": 81, "low": 73, "high": 89}})));
    // An `Err` answers 422 on both, with the typed error.
    assert_eq!(served.0[1], (422, serde_json::json!({"tag": "err", "err": "ValueError: need at least 7 days of sales, got 3"})));
    assert_eq!(served.0[2], (200, serde_json::json!(12.0)));
    assert!(served.1.iter().all(|calls| calls.len() == 2), "one call and one answer each: {:?}", served.1);
}

/// A module this machine does not have stops all four before they do any
/// work, naming it, in the same words.
#[test]
fn a_missing_module_stops_all_four_ways_in_the_same_words() {
    let dir = project(&PROGRAM.replace("import python \"statistics\"", "import python \"corvid_no_such_module\""));
    let root = dir.path();
    let traces = tempfile::tempdir().unwrap();

    let interpreted = corvid(root, &["run", "main.cor", "--target", "interp"]).env("CORVID_TEST_TRACE_DIR", traces.path()).output().unwrap();
    let served = corvid(root, &["serve", "main.cor", "--listen", "127.0.0.1:0"]).env("CORVID_TEST_TRACE_DIR", traces.path()).output().unwrap();
    build(root);
    let native = run_built(root, traces.path());
    let mut server = serve_support::built_server(root);
    without_named_python(&mut server);
    let built_server = server.stdin(Stdio::null()).env("CORVID_TEST_TRACE_DIR", traces.path()).output().unwrap();

    let words = refusal(&interpreted);
    assert!(words.contains("no module `corvid_no_such_module`"), "{words}");
    for (way, output) in [("corvid serve", &served), ("the built binary", &native), ("the built server", &built_server)] {
        assert!(!output.status.success(), "{way} started: {}", said(output));
        assert!(String::from_utf8_lossy(&output.stdout).lines().all(|line| !line.contains("listening")), "{way} listened: {}", said(output));
        assert_eq!(refusal(output), words, "{way}, then corvid run");
    }
}

/// A Python function whose answer is not of its declared type stops both
/// engines with the same words, shown where the call is written, as an
/// exception that stops a run is.
#[test]
fn an_answer_of_the_wrong_type_stops_both_engines_at_its_call_in_the_same_words() {
    let program = "import python \"./python/forecast\" as forecast effects: pure:\n    fn loaves() -> Int\n\nagent main() -> Int:\n    return forecast.loaves() + 1\n\ntraces:\n    location: env(\"CORVID_TEST_TRACE_DIR\")\n    keep: 720 hours\n";
    let dir = project(program);
    let root = dir.path();
    fs::write(root.join("python/forecast.py"), "def loaves():\n    return \"eighty\"\n").unwrap();
    let traces = tempfile::tempdir().unwrap();

    let interpreted = corvid(root, &["run", "main.cor", "--target", "interp"]).env("CORVID_TEST_TRACE_DIR", traces.path()).output().unwrap();
    build(root);
    let native = run_built(root, traces.path());

    let stderr = |output: &Output| String::from_utf8_lossy(&output.stderr).trim().to_string();
    let words = stderr(&interpreted);
    assert!(!interpreted.status.success(), "{}", said(&interpreted));
    assert!(words.starts_with("error: unusable reply: ") && words.contains("expected Int"), "{words}");
    assert!(words.contains("main.cor:5:12") && words.contains("return forecast.loaves() + 1"), "the place of the call: {words}");
    assert!(!native.status.success(), "{}", said(&native));
    assert_eq!(stderr(&native), words, "the built binary, then corvid run");
}
