//! `CORVID_TRACE_DISABLE=1` keeps what people typed off the disk, and
//! `CORVID_TRACE_PATH` names the one file it is recorded in, on every
//! command that runs a program and on the program built from it.
//!
//! Only native code once read the two variables. `corvid run --target
//! interp`, `corvid test`, `corvid eval`, `corvid act`, the job workers and
//! `corvid serve` recorded all the same, so someone who had turned
//! recording off still had every input in `target/trace`.
//!
//! One program is run every way, and what each way leaves is looked for by
//! a text that was passed in and is written in no source file.

mod serve_support;

use corvid_runtime::queue::{DurableQueueRuntime, QueueJobStatus};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const OFF: &str = "CORVID_TRACE_DISABLE";
const FILE: &str = "CORVID_TRACE_PATH";

/// What a person typed. The program's checks join it from two parts, so no
/// source file holds it.
const TYPED: &str = "Ada-private";

/// The program declares a `traces:` block, so its server and the program
/// built from it record too: turning recording off wins over the block.
const PROGRAM: &str = r#"traces:
    location: "kept"
    keep: 24 hours

prompt words(name: String) -> String:
    "Greet {name}."

@replayable
agent greeting(name: String) -> String:
    return words(name)

action greet(name: String) -> String requires anyone:
    return greeting(name)

agent main(name: String) -> String:
    return greeting(name)

server app:
    route GET "/hello/{name}" -> json String requires anyone:
        return greeting(path.name)

test greets_by_name:
    assert greeting("Ada-" + "private") == "hello there"

eval greets_well:
    said = greeting("Ada-" + "private")
    assert said == "hello there"
"#;

const SETTINGS: &str = "[project]\nname = \"greeter\"\n";

/// The ways to run the program: each command on each engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    RunInterpreted,
    RunNative,
    Built,
    Test,
    Eval,
    Act,
    JobInterpreted,
    JobNative,
    Serve,
    BuiltServer,
}

/// The native job runner goes last: it is built into `target/bin/` with
/// the `[jobs]` setting it runs under, which replaces the `corvid.toml`
/// there, and a program built before it refuses settings it was not built
/// with.
const WAYS: [Way; 10] = [
    Way::RunInterpreted,
    Way::RunNative,
    Way::Built,
    Way::Test,
    Way::Eval,
    Way::Act,
    Way::JobInterpreted,
    Way::Serve,
    Way::BuiltServer,
    Way::JobNative,
];

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// `command` with the model's stand-in, and recording as `asked` says and
/// nothing else in this process's environment.
fn asking<'a>(command: &'a mut Command, asked: &[(&str, &str)]) -> &'a mut Command {
    command
        .env_remove(OFF)
        .env_remove(FILE)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "hello there")
        .env("CORVID_MODEL", "mock-model")
        .stdin(Stdio::null())
        .envs(asked.iter().copied())
}

fn corvid(project: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(project);
    command
}

/// The project, with the program built both ways before anything is typed.
struct Project {
    home: tempfile::TempDir,
    built_server: Command,
}

impl Project {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("app");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src").join("main.cor"), PROGRAM).unwrap();
        std::fs::write(root.join("corvid.toml"), SETTINGS).unwrap();
        let built = corvid_test_paths::corvid_build_for_tests(env!("CARGO_BIN_EXE_corvid"))
            .args(["src/main.cor", "--target=native"])
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(built.status.success(), "corvid build: {}", said(&built));
        let built_server = serve_support::built_server_of(&root, "src/main.cor");
        Self { home, built_server }
    }

    fn root(&self) -> PathBuf {
        self.home.path().join("app")
    }

    /// The command that runs the program this way. A job's queue is outside
    /// the project: the queue holds what a job is given by its nature.
    fn command(&self, way: Way) -> Command {
        let root = self.root();
        match way {
            Way::RunInterpreted => corvid(&root, &["run", "--target", "interp", "--for-tests", "src/main.cor", "--", TYPED]),
            Way::RunNative => corvid(&root, &["run", "--target", "native", "--for-tests", "src/main.cor", "--", TYPED]),
            Way::Built => {
                let mut command = Command::new(root.join("target").join("bin").join(format!("main{}", std::env::consts::EXE_SUFFIX)));
                command.arg(TYPED).current_dir(&root);
                command
            }
            Way::Test => corvid(&root, &["test", "src/main.cor", "--live"]),
            Way::Eval => corvid(&root, &["eval", "src/main.cor"]),
            Way::Act => corvid(&root, &["act", "greet", "--for-tests", "--name", TYPED]),
            Way::JobInterpreted | Way::JobNative => {
                let queue = self.queue();
                let _ = std::fs::remove_file(&queue);
                DurableQueueRuntime::open(&queue).unwrap().enqueue("greeting", json!([TYPED]), 0, 0.0, None, None).unwrap();
                let tier = if way == Way::JobNative { "\n[jobs]\nrun = \"native\"\n" } else { "" };
                std::fs::write(root.join("corvid.toml"), format!("{SETTINGS}{tier}")).unwrap();
                let mut command = corvid(&root, &["jobs", "run", "--for-tests", "--source", "src/main.cor", "--workers", "1", "--max-runtime-ms", "4000", "--state"]);
                command.arg(queue);
                command
            }
            Way::Serve => corvid(&root, &["serve", "src/main.cor", "--for-tests", "--listen", "127.0.0.1:0"]),
            Way::BuiltServer => {
                let mut command = Command::new(self.built_server.get_program());
                command.env("CORVID_PORT", "0").current_dir(&root);
                command
            }
        }
    }

    fn queue(&self) -> PathBuf {
        self.home.path().join("jobs.sqlite")
    }

    /// Run the program this way, with recording as `asked` says: once, or
    /// twice on a server, which answers more than one request. Whether each
    /// answer of a server names its run; a command has none to name.
    fn run(&self, way: Way, asked: &[(&str, &str)]) -> Option<bool> {
        let mut command = self.command(way);
        asking(&mut command, asked);
        if matches!(way, Way::Serve | Way::BuiltServer) {
            let (child, port) = serve_support::serve_on_its_own_port(&mut command);
            let _server = Running(child);
            let mut named = Vec::new();
            for _ in 0..2 {
                let (status, headers, body) = serve_support::request(port, "GET", &format!("/hello/{TYPED}"), "", &[]).expect("an answer");
                assert_eq!((status, body), (200, json!("hello there")), "{way:?}");
                named.push(headers.iter().any(|(name, _)| name == "corvid-run"));
            }
            assert_eq!(named[0], named[1], "{way:?} {asked:?}: both answers name their run, or neither does");
            return Some(named[0]);
        }
        let output = command.output().unwrap();
        assert!(output.status.success(), "{way:?} {asked:?}: {}", said(&output));
        if matches!(way, Way::JobInterpreted | Way::JobNative) {
            let jobs = DurableQueueRuntime::open(&self.queue()).unwrap().list().unwrap();
            assert_eq!(jobs.iter().map(|job| job.status.clone()).collect::<Vec<_>>(), [QueueJobStatus::Succeeded], "{way:?}: {}", said(&output));
        }
        None
    }

    /// The files of the project that hold what was typed, apart from the
    /// programs built before it was. The folders a run records in go
    /// afterwards, so each way starts from none.
    fn holding_what_was_typed(&self) -> Vec<String> {
        let root = self.root();
        let mut holding = Vec::new();
        let mut folders = vec![root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap().flatten() {
                let path = entry.path();
                let within = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                if path.is_dir() {
                    if !["target/bin", "target/server", "target/cache"].contains(&within.as_str()) {
                        folders.push(path);
                    }
                } else if String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains(TYPED) {
                    holding.push(within);
                }
            }
        }
        for folder in ["target/trace", "kept"] {
            let _ = std::fs::remove_dir_all(root.join(folder));
        }
        holding.sort();
        holding
    }
}

/// How the way records when nothing is asked for: the folder its trace is
/// in, so the test knows there was something to turn off.
fn usual_folder(way: Way) -> &'static str {
    match way {
        Way::Built | Way::Serve | Way::BuiltServer => "kept/",
        Way::JobInterpreted | Way::JobNative => "target/trace/jobs/",
        _ => "target/trace/",
    }
}

/// The calls of the model that hold what was typed: one for each time the
/// program ran. A server is asked twice, and `corvid test` runs the test and
/// the eval.
fn recorded_calls(trace: &str) -> usize {
    trace.lines().filter(|line| line.contains("\"kind\":\"llm_call\"") && line.contains(TYPED)).count()
}

/// Wait for a command that must stop by itself, and give what it said.
fn stops(command: &mut Command) -> Output {
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn every_command_records_where_the_environment_says_or_not_at_all() {
    let project = Project::new();
    let named = project.home.path().join("named.jsonl");
    let named_text = named.to_str().unwrap();
    // Every way is tried before the test answers, so one failure names all
    // the commands that record round the switch.
    let mut wrong = Vec::new();
    for way in WAYS {
        let names_its_run = project.run(way, &[]);
        let usual = project.holding_what_was_typed();
        if names_its_run == Some(false) || usual.is_empty() || !usual.iter().all(|file| file.starts_with(usual_folder(way))) {
            wrong.push(format!("{way:?}, nothing asked for: recorded in {usual:?}"));
        }

        // Off, and off with a file named too: off wins over the file, and
        // over the program's own `traces:` block, whose folder is not made.
        for asked in [&[(OFF, "1")][..], &[(OFF, "1"), (FILE, named_text)][..]] {
            let names_its_run = project.run(way, asked);
            let folder_made = project.root().join("kept").exists();
            let left = project.holding_what_was_typed();
            if !left.is_empty() || named.exists() || folder_made || names_its_run == Some(true) {
                wrong.push(format!("{way:?} {asked:?}: recorded in {left:?}, the named file: {}, the declared folder: {folder_made}, an answer that names its run: {names_its_run:?}", named.exists()));
                let _ = std::fs::remove_file(&named);
            }
        }

        // The named file is the only one written, and what it held stays: a
        // built server once removed it as it started.
        let before = "{\"kind\":\"held_before\"}\n";
        std::fs::write(&named, before).unwrap();
        project.run(way, &[(FILE, named_text)]);
        let left = project.holding_what_was_typed();
        let text = std::fs::read_to_string(&named).unwrap_or_default();
        let runs = if matches!(way, Way::Test | Way::Serve | Way::BuiltServer) { 2 } else { 1 };
        if !left.is_empty() || !text.starts_with(before) || recorded_calls(&text) != runs {
            wrong.push(format!("{way:?}, a named file: recorded in {left:?}; the file holds {} of {runs} call(s) of the model, and what it held stayed: {}", recorded_calls(&text), text.starts_with(before)));
        }
        let _ = std::fs::remove_file(&named);

        // `true` may mean "off", so it is never taken as "record anyway".
        let mut command = project.command(way);
        let refused = stops(asking(&mut command, &[(OFF, "true")]));
        let left = project.holding_what_was_typed();
        if refused.status.success() || !said(&refused).contains("`CORVID_TRACE_DISABLE` is `true`") || !left.is_empty() {
            wrong.push(format!("{way:?}, {OFF}=true: {}, recorded in {left:?}, said: {}", refused.status, said(&refused)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A project of the program with no build, for the commands that need a
/// trace.
fn unbuilt() -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src").join("main.cor"), PROGRAM).unwrap();
    std::fs::write(project.path().join("corvid.toml"), SETTINGS).unwrap();
    project
}

/// `--record` takes the answers from the run's trace, so with recording off
/// it is refused before the run asks a model, not after.
#[test]
fn a_command_that_needs_a_trace_is_refused_when_recording_is_off() {
    let project = unbuilt();
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().to_str().unwrap();
    let record = ["run", "src/main.cor", "--target", "interp", "--for-tests", "--live", "--record", "--", TYPED];
    let promote = ["test", "--from-traces", folder, "--from-traces-source", "src/main.cor", "--promote"];
    let verify = ["verify", "--corpus", folder];
    for (what, args) in [("`corvid run --record`", &record[..]), ("`corvid test --from-traces --promote`", &promote[..]), ("`corvid verify`", &verify[..])] {
        let output = asking(&mut corvid(project.path(), args), &[(OFF, "1")]).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{what}: {}", said(&output));
        assert!(said(&output).contains(&format!("{what} works from the trace of a run it makes, and `{OFF}=1` turns traces off")), "{what}: {}", said(&output));
        assert!(!said(&output).contains("hello there"), "{what} ran nothing: {}", said(&output));
    }
    // The project's `.env` turns it off too, read as the run reads it.
    std::fs::write(project.path().join(".env"), format!("{OFF}=1\n")).unwrap();
    let output = asking(&mut corvid(project.path(), &record), &[]).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    assert!(!said(&output).contains("hello there") && !project.path().join("answers").exists(), "{}", said(&output));
}

/// With a named file, `--record` reads this run from it on either engine,
/// not an earlier one in the file or the newest in `target/trace`.
#[test]
fn record_takes_the_answers_of_this_run_from_the_named_file() {
    for engine in ["interp", "native"] {
        records_this_run(engine);
    }
}

fn records_this_run(engine: &str) {
    let project = unbuilt();
    let named = project.path().join("named.jsonl");
    let asked = [(FILE, named.to_str().unwrap())];
    let run = |more: &[&str], name: &str| {
        let mut args = vec!["run", "src/main.cor", "--target", engine, "--for-tests", "--live"];
        args.extend(more);
        args.extend(["--", name]);
        let output = asking(&mut corvid(project.path(), &args), &asked).output().unwrap();
        assert!(output.status.success(), "{engine}: {}", said(&output));
    };
    run(&[], "Earlier");
    run(&["--record"], TYPED);
    let answers = std::fs::read_to_string(project.path().join("answers").join("words.jsonl")).unwrap();
    assert!(answers.contains(TYPED) && !answers.contains("Earlier"), "{engine}: {answers}");
}

/// A command that opens a trace of its own would record round the switch,
/// so none does: each asks `corvid_runtime::trace_switch`.
#[test]
fn no_command_opens_a_trace_round_the_one_rule() {
    // Each reads the rule's answer first: the server's named file, and
    // `--promote`, which is refused when recording is off.
    const ASKED_FIRST: [&str; 2] = ["request_traces.rs", "trace_fresh.rs"];
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let mut folders: Vec<PathBuf> = ["corvid-cli", "corvid-driver", "corvid-vm", "corvid-repl"].iter().map(|name| crates.join(name).join("src")).collect();
    let (mut read, mut opens) = (0, Vec::new());
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != "tests" {
                    folders.push(path);
                }
            } else if name.ends_with(".rs") && name != "tests.rs" && !ASKED_FIRST.contains(&name.as_str()) {
                read += 1;
                let text = std::fs::read_to_string(&path).unwrap();
                let shipped = text.split("#[cfg(test)]").next().unwrap();
                if ["Tracer::open(", "Tracer::open_path(", ".trace_to("].iter().any(|opened| shipped.contains(opened)) {
                    opens.push(path);
                }
            }
        }
    }
    assert!(read > 100, "the sources are read: {read}");
    assert!(opens.is_empty(), "ask `corvid_runtime::trace_switch::Recording` instead of opening a trace: {opens:?}");
}
