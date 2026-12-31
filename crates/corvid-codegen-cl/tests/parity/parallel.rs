//! `parallel:` blocks in native code (native parallel arms NP-3c). Each
//! program runs on the interpreter and as a compiled binary, under the leak
//! detector: the arms borrow the locals they read, so every allocation is
//! released once, whichever arm finishes first.

use super::{assert_no_leaks, assert_parity, entry_name, ir_of, run_with_leak_detector, test_tools_lib_path};
use super::build_native_to_disk;
use corvid_runtime::{ProgrammaticApprover, Runtime, RuntimeError};
use std::sync::Arc;

const TOOLS: &str = "tool echo_string(s: String) -> Int\ntool greet_string(name: String) -> String\n\n";

/// The interpreter's answer, with `echo_string` failing as the test tools
/// library's answer does natively (text where an `Int` is declared).
fn interpret(ir: &corvid_ir::IrFile) -> Result<corvid_vm::Value, corvid_vm::InterpError> {
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("echo_string", |_args| async move {
            Err(RuntimeError::ToolFailed { tool: "echo_string".into(), message: "the lookup service is down".into() })
        })
        .tool("greet_string", |args| async move {
            Ok(serde_json::json!(format!("hi {}", args[0].as_str().unwrap_or_default())))
        })
        .build();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(ir, entry_name(ir), vec![], &runtime).await })
}

fn run_native(ir: &corvid_ir::IrFile) -> (String, String, std::process::ExitStatus) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin = build_native_to_disk(ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    run_with_leak_detector(&bin)
}

#[test]
fn arms_that_call_agents_bind_their_results() {
    assert_parity(
        "\
agent double(n: Int) -> Int:
    return n * 2

agent add(a: Int, b: Int) -> Int:
    return a + b

agent main() -> Int:
    x = 20
    parallel:
        left = double(x)
        right = add(x, 1)
    return left + right
",
        61,
    );
}

/// Two arms read one captured `String` and call a linked tool with it.
/// Each arm borrows the text; the parent releases it after the block, and
/// the tools' answers are released after they are used.
#[test]
fn arms_that_call_tools_share_a_captured_string() {
    let src = format!(
        "{TOOLS}\
agent main() -> String:
    name = \"ada\" + \" lovelace\"
    parallel:
        first = greet_string(name)
        second = greet_string(name + \"!\")
    return first + \" / \" + second
"
    );
    let ir = ir_of(&src);
    let agent = ir.agents.iter().find(|agent| agent.name == entry_name(&ir)).expect("entry agent");
    let interpreted = corvid_vm::printed_result(&ir, agent, &interpret(&ir).expect("interpreter run"));
    let (stdout, stderr, status) = run_native(&ir);
    assert!(status.success(), "compiled binary failed: {status:?} stderr={stderr}");
    assert_eq!(stdout.trim_end_matches(['\r', '\n']), interpreted, "the tiers disagree; stderr={stderr}");
    assert_no_leaks(&stderr, &src);
}

/// An arm whose tool fails fails the block, as on the interpreter: with no
/// `try` around it the program stops, naming the failing call.
#[test]
fn a_failing_arm_stops_the_program_as_on_the_interpreter() {
    let src = format!(
        "{TOOLS}\
agent main() -> Int:
    parallel:
        ok = echo_string(\"fine\")
        broken = echo_string(\"down\")
    return ok + broken
"
    );
    let ir = ir_of(&src);
    assert!(interpret(&ir).is_err(), "the interpreter fails the block");
    let (stdout, stderr, status) = run_native(&ir);
    assert!(!status.success(), "the compiled block should fail: stdout={stdout} stderr={stderr}");
    assert!(stderr.contains("echo_string"), "the failure names the call: {stderr}");
}

/// The arms of a compiled `parallel:` block wait at once: two calls that
/// each take 600 ms finish in about 600 ms, not 1.2 s, because each arm
/// suspends at its call and the other runs. `slow_answer` is a linked
/// `#[tool]` from the test tools library.
#[test]
fn compiled_arms_wait_at_once() {
    let src = "\
tool slow_answer(ms: Int) -> Int

agent main() -> Int:
    parallel:
        first = slow_answer(600)
        second = slow_answer(600)
    return first + second
";
    let ir = ir_of(src);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let start = crate::time_to_start_and_end_a_built_program();
    let ((stdout, stderr, status), took) = crate::run_timed(&bin);
    assert!(status.success(), "compiled binary failed: {status:?} stderr={stderr}");
    assert_eq!(stdout.trim(), "1200", "stderr={stderr}");
    // In sequence the calls alone take 1.2 s past the program's start and
    // end; at once, 0.6 s.
    assert!(took < start + std::time::Duration::from_millis(1000), "the arms did not wait at once: {took:?}, where a program that waits for nothing takes {start:?}");
    assert_no_leaks(&stderr, src);
}

/// An arm may call an agent that never reads the text it is passed. The
/// agent ends that parameter itself, so the arm gives it a reference of its
/// own and the parent's is still whole after the join. Before, the arm
/// passed the parent's reference and the binary stopped on a value
/// released twice.
#[test]
fn an_arm_whose_agent_ignores_its_argument_leaves_the_parents_value_whole() {
    assert_parity(
        "agent ignore(text: String) -> Int:\n    return 7\n\n\
         agent main() -> Int:\n    word = \"a\" + \"b\"\n    parallel:\n        a = ignore(word)\n        b = ignore(word)\n    return a + b + word.length()\n",
        16,
    );
}

/// A stream whose items each wait (`slow_answer` is a linked `#[tool]`),
/// and an agent that drains one, for the tests below that read one stream
/// from several arms at once.
const WAITING_STREAM: &str = "\
tool slow_answer(ms: Int) -> Int

agent numbers() -> Stream<Int>:
    yield slow_answer(31)
    yield slow_answer(32)
    yield slow_answer(33)
    yield slow_answer(34)

agent drain(s: Stream<Int>) -> Int:
    count = 0
    total = 0
    for n in s:
        count = count + 1
        total = total + n
    return count * 1000 + total
";

/// Four items, 31 to 34, each counted once by exactly one reader, however
/// the readers split them.
const EVERY_ITEM_ONCE: i64 = 4 * 1000 + 31 + 32 + 33 + 34;

/// Runs `src` on the interpreter and as a built binary under the leak
/// detector, and holds that both answer `expected`.
fn both_engines_answer(src: &str, expected: i64) {
    let ir = ir_of(src);
    let interpreted = interpret_with_slow_tool(&ir).expect("interpreter run");
    assert_eq!(interpreted, corvid_vm::Value::Int(expected), "interpreter");
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let (stdout, stderr, status) = run_with_leak_detector(&bin);
    assert!(status.success(), "compiled binary failed: {status:?} stderr={stderr}");
    assert_eq!(stdout.trim(), expected.to_string(), "stderr={stderr}");
    assert_no_leaks(&stderr, src);
}

/// One stream read by two arms gives each item to exactly one of them, on
/// both engines. An arm suspends mid-read while its item waits, and the
/// other asks the same stream for its next item. On the interpreter the
/// second reader waits its turn; in native code it now waits for the
/// stream's turn too, where before it borrowed the stream the first still
/// held and the binary aborted in the arm scheduler.
#[test]
fn one_stream_read_by_two_arms_gives_each_item_once() {
    let src = format!(
        "{WAITING_STREAM}
agent main() -> Int:
    s = numbers()
    parallel:
        a = drain(s)
        b = drain(s)
    return a + b
"
    );
    both_engines_answer(&src, EVERY_ITEM_ONCE);
}

/// Two arms that each take the first item of one stream whose items never
/// wait take its first and second items, on both engines: 1 + 2.
#[test]
fn two_arms_taking_one_item_each_take_the_first_two() {
    let src = "\
tool slow_answer(ms: Int) -> Int

agent count(n: Int) -> Stream<Int>:
    yield n
    yield n + 1
    yield n + 2

agent first_of(s: Stream<Int>) -> Int:
    for item in s:
        return item
    return 0

agent main() -> Int:
    s = count(1)
    parallel:
        a = first_of(s)
        b = first_of(s)
    return a + b
";
    both_engines_answer(src, 3);
}

/// The same, with the readers the runs of a `parallel for`.
#[test]
fn one_stream_read_by_a_parallel_for_gives_each_item_once() {
    let src = format!(
        "{WAITING_STREAM}
agent main() -> Int:
    s = numbers()
    drained = parallel for worker in [1, 2, 3], at most 3:
        drain(s)
    return drained[0] + drained[1] + drained[2]
"
    );
    both_engines_answer(&src, EVERY_ITEM_ONCE);
}

/// A reader waiting for a stream's turn inside `try ... timeout` gives up
/// at its deadline, as on the interpreter: the arm reading first holds the
/// turn across each 300 ms item, the other's 50 ms runs out while it
/// waits, and it takes its `else`, so the first arm reads every item.
#[test]
fn a_reader_waiting_its_turn_gives_up_at_its_deadline() {
    let src = "\
tool slow_answer(ms: Int) -> Int

agent slow_numbers() -> Stream<Int>:
    yield slow_answer(301)
    yield slow_answer(302)
    yield slow_answer(303)

agent drain(s: Stream<Int>) -> Int:
    count = 0
    total = 0
    for n in s:
        count = count + 1
        total = total + n
    return count * 1000 + total

agent first_of(s: Stream<Int>) -> Int:
    for item in s:
        return item
    return 0

agent first_in_time(s: Stream<Int>) -> Int:
    return try first_of(s) timeout 50 else -1

agent main() -> Int:
    s = slow_numbers()
    parallel:
        a = drain(s)
        b = first_in_time(s)
    return a * 10 + b
";
    both_engines_answer(src, (3 * 1000 + 301 + 302 + 303) * 10 - 1);
}

/// The interpreter with `slow_answer` answering after the time it is given,
/// as the test tools library's does natively.
fn interpret_with_slow_tool(ir: &corvid_ir::IrFile) -> Result<corvid_vm::Value, corvid_vm::InterpError> {
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("slow_answer", |args| async move {
            let ms = args[0].as_i64().unwrap_or(0);
            tokio::time::sleep(std::time::Duration::from_millis(ms.max(0) as u64)).await;
            Ok(serde_json::json!(ms))
        })
        .build();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(ir, entry_name(ir), vec![], &runtime).await })
}

/// A `parallel:` block and a `parallel for` that call the same agent
/// directly each run with their own plan. Both used to be looked up by the
/// agent they call, so the `parallel for`'s one-arm plan replaced the
/// block's two-arm one and the built program stopped at the block.
#[test]
fn a_block_and_a_parallel_for_calling_one_agent_keep_their_own_plans() {
    let src = "\
tool slow_answer(ms: Int) -> Int

agent wait_for(ms: Int) -> Int:
    return slow_answer(ms)

agent main() -> Int:
    x = 1
    y = 2
    parallel:
        a = wait_for(x)
        b = wait_for(y)
    drained = parallel for ms in [3, 4, 5], at most 3:
        wait_for(ms)
    return a + b + drained[0] + drained[1] + drained[2]
";
    both_engines_answer(src, 15);
}
