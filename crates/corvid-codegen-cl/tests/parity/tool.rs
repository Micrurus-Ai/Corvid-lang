use super::{
    assert_no_leaks, entry_name, ir_of, run_with_leak_detector_and_mocks, test_tools_lib_path,
};
use corvid_codegen_cl::build_native_to_disk;
use corvid_runtime::{ProgrammaticApprover, Runtime};
use corvid_vm::Value;
use std::sync::Arc;

#[track_caller]
fn assert_parity_with_mock_tools(src: &str, mocks: &[(&str, i64)], expected: i64) {
    let ir = ir_of(src);

    let mut builder = Runtime::builder().approver(Arc::new(ProgrammaticApprover::always_yes()));
    for (name, value) in mocks {
        let v = *value;
        let name_owned = name.to_string();
        builder = builder.tool(name_owned, move |_args| async move { Ok(serde_json::json!(v)) });
    }
    let runtime = builder.build();
    let interp_value = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .expect("interpreter run");
    assert_eq!(
        interp_value,
        Value::Int(expected),
        "interpreter result mismatch for source:\n{src}"
    );

    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("prog");
    let produced = build_native_to_disk(
        &ir,
        "corvid_parity_test",
        &bin_path,
        &[test_tools_lib_path().as_path()],
    )
    .expect("compile + link");

    let (stdout, stderr, status) = run_with_leak_detector_and_mocks(&produced, mocks);
    assert!(
        status.success(),
        "compiled binary exited non-zero: status={:?} stderr={stderr} stdout={stdout} src=\n{src}",
        status.code()
    );
    let compiled_value: i64 = stdout
        .trim()
        .lines()
        .next()
        .unwrap_or("")
        .parse()
        .unwrap_or_else(|e| panic!("parse stdout `{stdout}` as i64: {e}; src=\n{src}"));
    assert_eq!(
        compiled_value, expected,
        "compiled result mismatch for source:\n{src}\nstderr: {stderr}"
    );
    assert_no_leaks(&stderr, src);
}

#[track_caller]
fn assert_parity_prebuilt_tools<F>(src: &str, expected: i64, register_handlers: F)
where
    F: FnOnce(corvid_runtime::RuntimeBuilder) -> corvid_runtime::RuntimeBuilder,
{
    let ir = ir_of(src);

    let builder = Runtime::builder().approver(Arc::new(ProgrammaticApprover::always_yes()));
    let runtime = register_handlers(builder).build();
    let interp_value = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .expect("interpreter run");
    assert_eq!(
        interp_value,
        Value::Int(expected),
        "interpreter mismatch for src:\n{src}"
    );

    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("prog");
    let produced = build_native_to_disk(
        &ir,
        "corvid_parity_test",
        &bin_path,
        &[test_tools_lib_path().as_path()],
    )
    .expect("compile + link");
    let (stdout, stderr, status) = run_with_leak_detector_and_mocks(&produced, &[]);
    assert!(
        status.success(),
        "compiled binary exited non-zero: status={:?} stdout={stdout} stderr={stderr} src=\n{src}",
        status.code()
    );
    let compiled: i64 = stdout
        .trim()
        .lines()
        .next()
        .unwrap_or("")
        .parse()
        .unwrap_or_else(|e| panic!("parse stdout `{stdout}` as i64: {e}"));
    assert_eq!(
        compiled, expected,
        "compiled result mismatch for src:\n{src}\nstderr: {stderr}"
    );
    assert_no_leaks(&stderr, src);
}

#[test]
fn tool_returns_int_directly() {
    assert_parity_with_mock_tools(
        "tool answer() -> Int\n\nagent main() -> Int:\n    return answer()\n",
        &[("answer", 42)],
        42,
    );
}

#[test]
fn grounded_unwrap_discarding_sources_native_matches_interpreter() {
    let src = r#"
effect retrieval:
    data: grounded

tool grounded_echo(s: String) -> Grounded<String> uses retrieval
tool string_len(s: String) -> Int

agent main() -> Int:
    doc = grounded_echo("hello")
    raw = doc.unwrap_discarding_sources()
    return string_len(raw)
"#;
    assert_parity_prebuilt_tools(src, 5, |builder| {
        builder
            .tool("grounded_echo", |args| async move {
                Ok(serde_json::json!(args[0].as_str().unwrap()))
            })
            .tool("string_len", |args| async move {
                Ok(serde_json::json!(args[0].as_str().unwrap().chars().count() as i64))
            })
    });
}

/// A grounded value joined with one that has no source is a plain value
/// on both tiers: it goes where a `String` goes with nothing unwrapped
/// by hand (market readiness, item 8).
#[test]
fn a_join_with_an_unsourced_operand_is_plain_on_both_tiers() {
    let src = r#"
effect retrieval:
    data: grounded

tool grounded_echo(s: String) -> Grounded<String> uses retrieval
tool echo_string(s: String) -> String
tool string_len(s: String) -> Int

agent main() -> Int:
    g = grounded_echo("hello")
    joined = g + echo_string(" there")
    other = echo_string("oh, ") + g
    return string_len(joined) * 100 + string_len(other)
"#;
    assert_parity_prebuilt_tools(src, 1109, |builder| {
        builder
            .tool("grounded_echo", |args| async move { Ok(serde_json::json!(args[0].as_str().unwrap())) })
            .tool("echo_string", |args| async move { Ok(serde_json::json!(args[0].as_str().unwrap())) })
            .tool("string_len", |args| async move {
                Ok(serde_json::json!(args[0].as_str().unwrap().chars().count() as i64))
            })
    });
}

/// A `match` arm may join text to grounded text, as a statement may: the
/// common way to say something around a cited answer is to match on the
/// `Result` a `try` gives.
#[test]
fn text_joined_to_grounded_text_in_a_match_arm_matches_the_interpreter() {
    let src = r#"
effect retrieval:
    data: grounded

tool grounded_echo(s: String) -> Grounded<String> uses retrieval
tool string_len(s: String) -> Int

agent described(found: Result<Grounded<String>, String>) -> String:
    return match found:
        Ok(reply) -> "answer: " + reply + "."
        Err(why) -> why

agent main() -> Int:
    a = described(Ok(grounded_echo("dentist")))
    b = described(Err("none"))
    return string_len(a) * 100 + string_len(b)
"#;
    assert_parity_prebuilt_tools(src, 1604, |builder| {
        builder
            .tool("grounded_echo", |args| async move { Ok(serde_json::json!(args[0].as_str().unwrap())) })
            .tool("string_len", |args| async move {
                Ok(serde_json::json!(args[0].as_str().unwrap().chars().count() as i64))
            })
    });
}

#[test]
fn grounded_string_concat_native_matches_interpreter() {
    let src = r#"
effect retrieval:
    data: grounded

tool grounded_echo(s: String) -> Grounded<String> uses retrieval
tool string_len(s: String) -> Int

agent add_suffix(value: Grounded<String>) -> Grounded<String>:
    return value + " world"

agent main() -> Int:
    g = grounded_echo("hello")
    suffix = add_suffix(g)
    prefix = ("hello " + g) + ""
    combined = prefix + suffix
    return string_len(combined.unwrap_discarding_sources())
"#;
    assert_parity_prebuilt_tools(src, 22, |builder| {
        builder
            .tool("grounded_echo", |args| async move {
                Ok(serde_json::json!(args[0].as_str().unwrap()))
            })
            .tool("string_len", |args| async move {
                Ok(serde_json::json!(
                    args[0].as_str().unwrap().chars().count() as i64
                ))
            })
    });
}

#[test]
fn tool_result_in_arithmetic() {
    assert_parity_with_mock_tools(
        "tool base() -> Int\n\nagent main() -> Int:\n    return base() * 2 + 5\n",
        &[("base", 10)],
        25,
    );
}

#[test]
fn tool_result_in_conditional() {
    assert_parity_with_mock_tools(
        "tool flag() -> Int\n\nagent main() -> Int:\n    f = flag()\n    if f > 0:\n        return 100\n    return 200\n",
        &[("flag", 7)],
        100,
    );
}

#[test]
fn tool_result_in_conditional_false_branch() {
    assert_parity_with_mock_tools(
        "tool flag() -> Int\n\nagent main() -> Int:\n    f = flag()\n    if f > 0:\n        return 100\n    return 200\n",
        &[("flag", -1)],
        200,
    );
}

#[test]
fn two_tools_added() {
    assert_parity_with_mock_tools(
        "tool a() -> Int\ntool b() -> Int\n\nagent main() -> Int:\n    return a() + b()\n",
        &[("a", 30), ("b", 12)],
        42,
    );
}

#[test]
fn tool_called_from_helper_agent() {
    assert_parity_with_mock_tools(
        "tool leaf() -> Int\n\nagent helper() -> Int:\n    return leaf() + 1\n\nagent main() -> Int:\n    return helper() * 10\n",
        &[("leaf", 4)],
        50,
    );
}

#[test]
fn tool_takes_int_arg() {
    assert_parity_prebuilt_tools(
        "tool double_int(n: Int) -> Int\n\nagent main() -> Int:\n    return double_int(21)\n",
        42,
        |b| {
            b.tool("double_int", |args| async move {
                let n = args[0].as_i64().unwrap();
                Ok(serde_json::json!(n * 2))
            })
        },
    );
}

#[test]
fn tool_takes_two_int_args() {
    assert_parity_prebuilt_tools(
        "tool add_two(a: Int, b: Int) -> Int\n\nagent main() -> Int:\n    return add_two(17, 25)\n",
        42,
        |b| {
            b.tool("add_two", |args| async move {
                let a = args[0].as_i64().unwrap();
                let b = args[1].as_i64().unwrap();
                Ok(serde_json::json!(a + b))
            })
        },
    );
}

#[test]
fn tool_takes_string_arg_returns_int() {
    assert_parity_prebuilt_tools(
        "tool string_len(s: String) -> Int\n\nagent main() -> Int:\n    return string_len(\"hello world\")\n",
        11,
        |b| {
            b.tool("string_len", |args| async move {
                let s = args[0].as_str().unwrap();
                Ok(serde_json::json!(s.chars().count() as i64))
            })
        },
    );
}

#[test]
fn approve_before_dangerous_tool_compiles_and_runs() {
    assert_parity_prebuilt_tools(
        "tool double_int(n: Int) -> Int dangerous\n\nagent main() -> Int:\n    approve DoubleInt(5)\n    return double_int(5)\n",
        10,
        |b| {
            b.tool("double_int", |args| async move {
                let n = args[0].as_i64().unwrap();
                Ok(serde_json::json!(n * 2))
            })
        },
    );
}

#[test]
fn tool_roundtrips_string() {
    assert_parity_prebuilt_tools(
        "tool greet_string(name: String) -> String\ntool string_len(s: String) -> Int\n\nagent main() -> Int:\n    g = greet_string(\"world\")\n    return string_len(g)\n",
        8,
        |b| {
            b.tool("greet_string", |args| async move {
                let name = args[0].as_str().unwrap();
                Ok(serde_json::json!(format!("hi {name}")))
            })
            .tool("string_len", |args| async move {
                let s = args[0].as_str().unwrap();
                Ok(serde_json::json!(s.chars().count() as i64))
            })
        },
    );
}

/// A tool call in a `match` arm compiles natively: only the arm taken
/// calls its tool, and nothing the call allocates outlives the arm (the
/// harness checks the allocator balances).
#[test]
fn a_tool_call_in_a_match_arm_runs_only_on_its_arm() {
    assert_parity_with_mock_tools(
        "tool a() -> Int\ntool b() -> Int\n\nagent pick(x: Option<Int>) -> Int:\n    return match x:\n        Some(v) -> v + a()\n        None -> b()\n\nagent main() -> Int:\n    return pick(Some(1)) + pick(None)\n",
        &[("a", 10), ("b", 100)],
        111,
    );
}

/// A runtime tool returning a reference-counted value in an arm: the
/// text is released on the arm's own path.
#[test]
fn a_runtime_tool_returning_text_in_a_match_arm_releases_it() {
    assert_parity_with_mock_tools(
        "tool uuid_v4() -> String\n\nagent width(x: Option<Int>) -> Int:\n    return match x:\n        Some(v) -> uuid_v4().length() + v\n        None -> 0\n\nagent main() -> Int:\n    return width(Some(1)) + width(None)\n",
        &[],
        37,
    );
}
