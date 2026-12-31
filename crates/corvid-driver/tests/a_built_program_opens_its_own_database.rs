//! std:db's `db_open`, `db_query` and `db_execute` run in a built program
//! as on the interpreter: the same program opens a SQLite file under the
//! `[io] root` its configuration declares, writes and reads it with every
//! kind of parameter (text that looks like SQL is bound as data), is
//! answered `Err` for a statement SQLite refuses and for a path that leaves
//! the root, and for a parameter whose kind no database takes, opens `":memory:"`, compares handles, and gives the same answer
//! on both engines. With no root configured, both refuse a file alike. Each
//! engine records `db_open` in the same form, and replays a recording made
//! on either as the other does.

use std::path::{Path, PathBuf};
use std::process::Command;

use corvid_driver::{build_or_get_cached_native, compile_to_ir_with_config_at_path, load_io_tool_policy, native_ability, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

const PROGRAM: &str = r#"import "std:db" use db_open, db_query, db_execute, db_param_text, db_param_int, db_param_float, db_param_bool, db_param_null, db_param

agent wrote(handle: DbHandle, id: Int, customer: String) -> String:
    return match db_execute(handle, "insert into orders (id, customer, total, paid, note) values (?1, ?2, ?3, ?4, ?5)", [db_param_int(id), db_param_text(customer), db_param_float(12.5), db_param_bool(true), db_param_null()]):
        Ok(done) -> done.rows_affected.to_string() + " written"
        Err(why) -> "refused: " + why

agent counted(handle: DbHandle, customer: String) -> String:
    return match db_query(handle, "select id from orders where customer = ?1 and total = ?2 and paid = ?3 and note is ?4", [db_param_text(customer), db_param_float(12.5), db_param_bool(true), db_param_null()]):
        Ok(rows) -> rows.length().to_string() + " rows"
        Err(why) -> "refused: " + why

agent misspelled(handle: DbHandle) -> String:
    written = match db_execute(handle, "insert into orders (id, customer) values (?1, ?2)", [db_param_int(3), db_param("customer", "Text", false)]):
        Ok(done) -> "written as nothing"
        Err(why) -> why
    read = match db_query(handle, "select id from orders where customer is ?1", [db_param("customer", "text", false)]):
        Ok(rows) -> "asked for nothing"
        Err(why) -> why
    left = match db_query(handle, "select id from orders where id = 3", []):
        Ok(rows) -> rows.length().to_string() + " stored"
        Err(why) -> why
    return written + " | " + read + " | " + left

agent opened(path: String) -> String:
    return match db_open(path):
        Ok(handle) -> "opened"
        Err(why) -> "refused: " + why

agent compared(handle: DbHandle) -> String:
    return match db_open(":memory:"):
        Ok(other) -> (handle == handle).to_string() + " " + (handle == other).to_string() + " " + (handle != other).to_string()
        Err(why) -> "refused: " + why

agent used(handle: DbHandle) -> String:
    made = match db_execute(handle, "create table orders (id integer, customer text, total real, paid integer, note text)", []):
        Ok(done) -> "made"
        Err(why) -> "refused: " + why
    bad = match db_query(handle, "select nonsense from", []):
        Ok(rows) -> "no error"
        Err(why) -> "refused: " + why
    return made + " | " + wrote(handle, 1, "ada") + " | " + wrote(handle, 2, "'; drop table orders; --") + " | " + counted(handle, "ada") + " | " + counted(handle, "'; drop table orders; --") + " | " + counted(handle, "nobody") + " | " + bad + " | " + misspelled(handle) + " | " + compared(handle)

agent main() -> String:
    tail = opened("../outside.sqlite") + " | " + opened(":memory:")
    return match db_open("orders.sqlite"):
        Ok(handle) -> used(handle) + " | " + tail
        Err(why) -> "refused: " + why + " | " + tail
"#;

/// Both engines' answer with a root, in full: SQLite's own words for the
/// bad statement, and the confinement's for the path outside the root,
/// are part of what must match.
const EXPECTED_PARTS: [&str; 13] = [
    "made",
    "1 written",
    "1 written",
    "1 rows",
    "1 rows",
    "0 rows",
    "refused: std.db sqlite error: ",
    "std.db: parameter 2 has the kind `Text`, which is not one a database takes: `Int`, `Float`, `String`, `Bool` or `Null`",
    "std.db: parameter 1 has the kind `text`",
    "0 stored",
    "true false true",
    "refused: ",
    "opened",
];

struct Project {
    dir: tempfile::TempDir,
    source: PathBuf,
    ir: corvid_ir::IrFile,
}

impl Project {
    fn root(&self) -> PathBuf {
        self.dir.path().join("data")
    }

    fn config(&self) -> PathBuf {
        self.dir.path().join("corvid.toml")
    }

    /// Empties the root, so a run starts with no database.
    fn clear_root(&self) {
        let _ = std::fs::remove_dir_all(self.root());
        std::fs::create_dir_all(self.root()).unwrap();
    }
}

fn project(config: &str) -> Project {
    std::env::remove_var("CORVID_IO_ROOT");
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), config).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, PROGRAM).unwrap();
    let ir = compile_to_ir_with_config_at_path(PROGRAM, &source, None).expect("program compiles");
    let project = Project { dir, source, ir };
    project.clear_root();
    project
}

fn configured() -> Project {
    project("[io]\nroot = \"data\"\n")
}

async fn interpreted(project: &Project, trace: Option<&Path>, replay: Option<&Path>) -> String {
    let mut builder = Runtime::builder().io_policy(load_io_tool_policy(&project.source));
    if let Some(trace) = trace {
        builder = builder.trace_to(trace);
    }
    if let Some(replay) = replay {
        builder = builder.replay_from(replay);
    }
    let runtime = builder.build();
    let value = run_ir_with_runtime(&project.ir, None, vec![], &runtime).await.expect("interpreter run");
    let Value::String(text) = value else { panic!("expected a String, got {value:?}") };
    text.to_string()
}

fn binary(project: &Project) -> PathBuf {
    assert_eq!(native_ability(&project.ir), Ok(()), "the program builds");
    corvid_test_paths::linked_test_tools_staticlib();
    build_or_get_cached_native(&project.source, PROGRAM, &project.ir, None).expect("native build").path
}

/// Runs the built program with `config` as its carried configuration.
fn built(binary: &Path, config: &Path, trace: Option<&Path>, replay: Option<&Path>) -> String {
    let mut command = Command::new(binary);
    command.env("CORVID_CONFIG", config).env_remove("CORVID_IO_ROOT").env_remove("CORVID_TRACE_PATH").env_remove("CORVID_REPLAY_TRACE_PATH");
    if let Some(trace) = trace {
        command.env("CORVID_TRACE_PATH", trace);
    }
    if let Some(replay) = replay {
        command.env("CORVID_REPLAY_TRACE_PATH", replay);
    }
    let output = command.output().expect("run the built program");
    assert!(output.status.success(), "the built program failed: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

fn assert_parts(said: &str) {
    let parts: Vec<&str> = said.split(" | ").collect();
    assert_eq!(parts.len(), EXPECTED_PARTS.len(), "{said}");
    for (part, expected) in parts.iter().zip(EXPECTED_PARTS) {
        assert!(part.starts_with(expected), "`{part}` should start with `{expected}` in: {said}");
    }
}

/// Each `db_open` result a trace records, as written.
fn recorded_opens(trace: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(trace)
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|event| event["kind"] == "tool_result" && event["tool"] == "db_open")
        .map(|event| event["result"].clone())
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_built_program_writes_and_reads_its_database_as_the_interpreter_does() {
    let project = configured();
    let on_interpreter = interpreted(&project, None, None).await;
    assert_parts(&on_interpreter);
    assert!(project.root().join("orders.sqlite").exists(), "the database is under the root");

    project.clear_root();
    let binary = binary(&project);
    let as_built = built(&binary, &project.config(), None, None);
    assert_eq!(as_built, on_interpreter, "the same answer on both engines");
    assert!(project.root().join("orders.sqlite").exists(), "the database is under the root");
    assert!(!project.dir.path().join("outside.sqlite").exists(), "nothing was opened outside the root");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_no_root_both_engines_refuse_a_file_alike() {
    // A configuration with no `[io]` section, and no `CORVID_IO_ROOT`.
    let project = project("[llm]\n");
    let on_interpreter = interpreted(&project, None, None).await;
    assert!(on_interpreter.starts_with("refused: "), "{on_interpreter}");
    assert!(on_interpreter.contains("[io] root"), "the refusal names the missing setting: {on_interpreter}");
    assert!(on_interpreter.ends_with(" | opened"), "`:memory:` needs no root: {on_interpreter}");

    let binary = binary(&project);
    let as_built = built(&binary, &project.config(), None, None);
    assert_eq!(as_built, on_interpreter, "the same refusal on both engines");
    assert!(!project.dir.path().join("orders.sqlite").exists(), "no database was opened in the working directory");
    assert!(!project.dir.path().join("src/orders.sqlite").exists(), "no database was opened beside the source");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn both_engines_record_db_open_alike_and_replay_each_others_recordings() {
    let project = configured();
    let binary = binary(&project);

    let traces = project.dir.path().join("traces");
    let interpreted_answer = interpreted(&project, Some(&traces), None).await;
    let interpreter_trace = std::fs::read_dir(&traces).unwrap().next().unwrap().unwrap().path();
    project.clear_root();
    let native_trace = project.dir.path().join("native.jsonl");
    let built_answer = built(&binary, &project.config(), Some(&native_trace), None);
    assert_eq!(built_answer, interpreted_answer);

    // `db_open` is recorded in one form, byte for byte, on both engines:
    // three opens, since the path outside the root is refused before it
    // opens anything.
    let from_interpreter = recorded_opens(&interpreter_trace);
    assert_eq!(from_interpreter.len(), 3, "{from_interpreter:?}");
    assert_eq!(serde_json::to_string(&recorded_opens(&native_trace)).unwrap(), serde_json::to_string(&from_interpreter).unwrap());

    // Each engine replays either recording as the other does. A replay
    // must not write the database, so replay's quarantine blocks the
    // program's first `db_execute`, the run takes another path, and both
    // engines stop it as a divergence at the same step.
    for trace in [&interpreter_trace, &native_trace] {
        project.clear_root();
        let on_interpreter = interpreted_replay(&project, trace).await;
        project.clear_root();
        let as_built = built_replay(&binary, &project.config(), trace);
        assert_eq!(as_built, on_interpreter, "the same replay of {} on both engines", trace.display());
        assert!(!project.root().join("orders.sqlite").exists() || std::fs::metadata(project.root().join("orders.sqlite")).unwrap().len() == 0, "a replay writes no rows");
    }
}

/// The step at which the interpreter's replay of `trace` diverges.
async fn interpreted_replay(project: &Project, trace: &Path) -> u64 {
    let runtime = Runtime::builder().io_policy(load_io_tool_policy(&project.source)).replay_from(trace).build();
    let error = run_ir_with_runtime(&project.ir, None, vec![], &runtime).await.expect_err("the replay diverges");
    let text = format!("{error:?}");
    let step = text.split("ReplayDivergence { step: ").nth(1).expect("a replay divergence").split(',').next().unwrap();
    step.parse().unwrap()
}

/// The step at which the built program's replay of `trace` diverges.
fn built_replay(binary: &Path, config: &Path, trace: &Path) -> u64 {
    let output = Command::new(binary)
        .env("CORVID_CONFIG", config)
        .env_remove("CORVID_IO_ROOT")
        .env_remove("CORVID_TRACE_PATH")
        .env("CORVID_REPLAY_TRACE_PATH", trace)
        .output()
        .expect("run the built program");
    assert!(!output.status.success(), "the replay diverges");
    let said = String::from_utf8_lossy(&output.stderr);
    let step = said.split("replay divergence at step ").nth(1).unwrap_or_else(|| panic!("a replay divergence: {said}"));
    step.split(' ').next().unwrap().parse().unwrap()
}
