//! A program that nests deeply runs on a thread with a small stack, as a
//! server's worker thread or a test's is, or stops with a sentence. It
//! never overflows the interpreter's stack.
//!
//! An overflow aborts the whole process, so each program runs in a child
//! process of this test binary: an overflow is then a failed test that
//! says so, not a harness that dies.

use super::*;

/// A thread's stack in a server's worker pool, and in a test.
const SMALL_STACK: usize = 2 * 1024 * 1024;

/// Set in the child process to the program to run.
const CHILD: &str = "CORVID_DEEP_PROGRAM_CHILD";

/// An agent that calls itself `n` deep, one call per level.
const RECURSIVE_AGENT: &str = "\
agent depth(n: Int) -> Int:
    if n == 0:
        return 0
    return 1 + depth(n - 1)

agent main() -> Int:
    return depth(200)
";

/// Each level calls the next inside an `if` inside a `for`, so a level
/// nests a loop's block and an `if`'s block as well as the call.
const NESTED_BLOCKS: &str = "\
agent depth(n: Int) -> Int:
    if n == 0:
        return 0
    found = 0
    for step in [1]:
        if step > 0:
            found = step + depth(n - 1)
    return found

agent main() -> Int:
    return depth(200)
";

/// A recursion with no base case.
const ENDLESS: &str = "\
agent forever(n: Int) -> Int:
    return forever(n + 1)

agent main() -> Int:
    return forever(0)
";

fn program(name: &str) -> &'static str {
    match name {
        "recursive_agent" => RECURSIVE_AGENT,
        "nested_blocks" => NESTED_BLOCKS,
        "endless" => ENDLESS,
        other => panic!("no program named {other}"),
    }
}

/// Runs the program named by [`CHILD`] on a [`SMALL_STACK`] thread, as a
/// server's worker would, and prints what it gave. Only the child runs it.
#[test]
#[ignore = "run by the tests below in a child process"]
fn run_the_named_program_on_a_small_stack() {
    let name = std::env::var(CHILD).expect("the program to run");
    let ir = ir_of(program(&name));
    let given = std::thread::Builder::new()
        .stack_size(SMALL_STACK)
        .spawn(move || {
            let runtime = empty_runtime();
            let executor = tokio::runtime::Builder::new_current_thread().build().expect("executor");
            match executor.block_on(run_agent(&ir, "main", vec![], &runtime)) {
                Ok(value) => format!("value: {value:?}"),
                Err(error) => format!("stopped: {error}"),
            }
        })
        .expect("thread")
        .join()
        .expect("the program's thread");
    println!("\nGAVE: {given}");
}

/// What the named program gave in a child process, or why it gave nothing.
fn run_in_a_child(name: &str) -> String {
    let output = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args([
            "tests::deep_programs::run_the_named_program_on_a_small_stack",
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD, name)
        .output()
        .expect("the child process");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    match stdout.split_once("\nGAVE: ").map(|(_, rest)| rest.lines().next().unwrap_or_default()) {
        Some(given) => given.to_string(),
        None => panic!(
            "the program `{name}` gave nothing; its process ended with {:?}\n{stderr}",
            output.status
        ),
    }
}

#[test]
fn a_recursive_agent_two_hundred_calls_deep_runs_on_a_small_stack() {
    assert_eq!(run_in_a_child("recursive_agent"), "value: Int(200)");
}

#[test]
fn calls_nested_in_loops_and_ifs_two_hundred_deep_run_on_a_small_stack() {
    assert_eq!(run_in_a_child("nested_blocks"), "value: Int(200)");
}

#[test]
fn a_recursion_with_no_base_case_stops_with_a_sentence() {
    let given = run_in_a_child("endless");
    assert!(
        given.contains("calls nested more than 10000 deep, so the run stopped"),
        "{given}"
    );
}
