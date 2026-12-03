//! A compiled binary records its runs where its program's `traces:` says
//! (lineage L5), as `corvid serve` does, never into the directory it was
//! started in by default.

use super::{ir_of, test_tools_lib_path};
use corvid_codegen_cl::build_native_to_disk;
use std::path::Path;

/// Build `src` and run the binary with `cwd` as its working directory and
/// no operator override of where traces go.
fn run_in(src: &str, cwd: &Path, build: &Path) -> std::process::Output {
    let ir = ir_of(src);
    let binary = build_native_to_disk(&ir, "corvid_traces_test", &build.join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let mut command = crate::native_command(binary);
    command.current_dir(cwd).env_remove("CORVID_TRACE_PATH").env_remove("CORVID_TRACE_DISABLE");
    command.output().expect("run compiled binary")
}

fn traces_in(dir: &Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect())
        .unwrap_or_default()
}

const CALL: &str = "tool greet_string(name: String) -> String\n\nagent main() -> String:\n    return greet_string(\"ada\")\n";

#[test]
fn a_traces_block_records_the_run_under_its_location() {
    let build = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let runs = build.path().join("runs");
    let src = format!("traces:\n    location: \"{}\"\n    keep: 24 hours\n\n{CALL}", runs.display().to_string().replace('\\', "/"));
    let output = run_in(&src, cwd.path(), build.path());
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(traces_in(&runs).len(), 1, "one run under the declared location");
    assert!(!cwd.path().join("target").exists(), "nothing written where the binary was started");
}

#[test]
fn no_declaration_and_traces_none_record_nothing() {
    for src in [CALL.to_string(), format!("traces: none\n\n{CALL}")] {
        let build = tempfile::tempdir().unwrap();
        let cwd = tempfile::tempdir().unwrap();
        let output = run_in(&src, cwd.path(), build.path());
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(!cwd.path().join("target").exists(), "no trace in the working directory: {src}");
    }
}

#[test]
fn a_location_that_names_an_unset_variable_stops_the_binary_by_name() {
    let build = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let src = format!("traces:\n    location: env(\"CORVID_TEST_L5_UNSET_DIR\")\n    keep: 24 hours\n\n{CALL}");
    let output = run_in(&src, cwd.path(), build.path());
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("CORVID_TEST_L5_UNSET_DIR"), "{stderr}");
}
