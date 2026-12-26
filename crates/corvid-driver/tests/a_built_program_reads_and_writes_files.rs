//! std:io's tools run in a built program as on the interpreter: the same
//! program writes, reads and lists files under the `[io] root` its
//! configuration declares, is answered `Err` for a missing file and for a
//! path that leaves the root, reads an image's type, and gives the same answer on both engines.
//! With no root configured, both refuse every call with the same message.
//! A recording made on one engine replays on the other without touching
//! the files.

use std::path::{Path, PathBuf};
use std::process::Command;

use corvid_driver::{build_or_get_cached_native, compile_to_ir_with_config_at_path, load_io_tool_policy, native_ability, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

const PROGRAM: &str = r#"import "std:io" use io_read_text, io_write_text, io_list_dir, io_read_image

agent read(path: String) -> String:
    return match io_read_text(path):
        Ok(file) -> file.contents + " (" + file.bytes.to_string() + " bytes)"
        Err(why) -> "refused: " + why

agent wrote(path: String, text: String) -> String:
    return match io_write_text(path, text):
        Ok(file) -> file.bytes.to_string() + " bytes written"
        Err(why) -> "refused: " + why

agent listed(path: String) -> String:
    return match io_list_dir(path):
        Ok(entries) -> entries.length().to_string() + " entries"
        Err(why) -> "refused: " + why

agent image(path: String) -> String:
    return match io_read_image(path):
        Ok(found) -> found.media_type
        Err(why) -> "refused: " + why

agent main() -> String:
    written = wrote("notes/today.txt", "bread at nine")
    return written + " | " + read("notes/today.txt") + " | " + listed("notes") + " | " + read("notes/missing.txt") + " | " + read("../outside.txt") + " | " + image("pic.png")
"#;

/// The words both engines' answers share for each part, in order.
const EXPECTED_PARTS: [&str; 6] = [
    "13 bytes written",
    "bread at nine (13 bytes)",
    "1 entries",
    "refused: ",
    "refused: ",
    "image/png",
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

    /// Empties the root, so a run starts with no notes, and puts back the
    /// image the program reads.
    fn clear_root(&self) {
        let _ = std::fs::remove_dir_all(self.root());
        std::fs::create_dir_all(self.root().join("notes")).unwrap();
        std::fs::write(self.root().join("pic.png"), b"\x89PNG\r\n\x1a\nnot a real picture").unwrap();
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_built_program_reads_writes_and_lists_files_as_the_interpreter_does() {
    let project = configured();
    let on_interpreter = interpreted(&project, None, None).await;
    assert_parts(&on_interpreter);
    assert_eq!(std::fs::read_to_string(project.root().join("notes/today.txt")).unwrap(), "bread at nine");

    project.clear_root();
    let binary = binary(&project);
    let as_built = built(&binary, &project.config(), None, None);
    assert_eq!(as_built, on_interpreter, "the same answer on both engines");
    assert_eq!(std::fs::read_to_string(project.root().join("notes/today.txt")).unwrap(), "bread at nine");
    assert!(!project.dir.path().join("outside.txt").exists(), "nothing was written outside the root");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_no_root_both_engines_refuse_every_call_alike() {
    // A configuration with no `[io]` section, and no `CORVID_IO_ROOT`.
    let project = project("[llm]\n");
    let on_interpreter = interpreted(&project, None, None).await;
    let parts: Vec<&str> = on_interpreter.split(" | ").collect();
    assert!(parts.iter().all(|part| part.starts_with("refused: ")), "{on_interpreter}");
    assert!(on_interpreter.contains("[io] root"), "the refusal names the missing setting: {on_interpreter}");

    let binary = binary(&project);
    let as_built = built(&binary, &project.config(), None, None);
    assert_eq!(as_built, on_interpreter, "the same refusals on both engines");
    assert!(!project.root().join("notes/today.txt").exists(), "nothing was written");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_recording_from_one_engine_replays_on_the_other_without_the_files() {
    let project = configured();
    let binary = binary(&project);

    // Recorded on the interpreter, replayed as a built program.
    let traces = project.dir.path().join("traces");
    let recorded = interpreted(&project, Some(&traces), None).await;
    let trace = std::fs::read_dir(&traces).unwrap().next().unwrap().unwrap().path();
    project.clear_root();
    let replayed = built(&binary, &project.config(), None, Some(&trace));
    assert_eq!(replayed, recorded);
    assert!(!project.root().join("notes/today.txt").exists(), "a replay writes nothing");

    // Recorded as a built program, replayed on the interpreter.
    let native_trace = project.dir.path().join("native.jsonl");
    let recorded = built(&binary, &project.config(), Some(&native_trace), None);
    project.clear_root();
    let replayed = interpreted(&project, None, Some(&native_trace)).await;
    assert_eq!(replayed, recorded);
    assert!(!project.root().join("notes/today.txt").exists(), "a replay writes nothing");
}
