//! End-to-end integration test for L-3: native prompt returns of
//! `Type::Struct(_)`.
//!
//! Compiles a Corvid source that declares a struct with one field of
//! each supported scalar type (`Int`, `Bool`, `Float`, `String`),
//! returns it from a prompt, runs the resulting native binary against
//! a mock LLM whose JSON reply matches the struct schema, and asserts
//! the agent observes the decoded fields.
//!
//! Three observations the test pins simultaneously:
//!
//! 1. The codegen-emitted decoder reads every field type correctly
//!    (the agent body extracts the `Int` field for stdout, but the
//!    struct destructor walks every field on scope-exit so the
//!    `String` field's refcount must be valid for the program to
//!    exit cleanly without a crash).
//! 2. The schema literal embedded in the binary is well-formed
//!    JSON Schema — if the schema's compact serialisation broke,
//!    the system prompt would carry malformed text and the LLM
//!    would never produce a parseable reply (parse retries would
//!    exhaust and the bridge would panic).
//! 3. The decoder/bridge integration round-trips: bridge calls
//!    decoder, decoder returns non-zero ptr, bridge returns ptr,
//!    agent body reads field, prints it.
//!
//! The agent's entry-boundary return type is `Int` rather than the
//! struct itself because the entry-boundary check still rejects
//! struct-typed entry agents until phase 20n-C commit 5 lifts that
//! restriction. Returning a scalar extracted from the struct is the
//! correct shape to test the prompt-bridge struct path in isolation.

use corvid_codegen_cl::build_native_to_disk;
use corvid_ir::lower;
use corvid_resolve::resolve;
use corvid_syntax::{lex, parse_file};
use corvid_types::typecheck;
use std::path::PathBuf;
use std::process::Command;

const STRUCT_PROMPT_SRC: &str = r#"
type Decision:
    code: Int
    confidence: Float
    approved: Bool
    reason: String

prompt classify(amount: Int) -> Decision:
    """Classify amount {amount}"""

agent run(amount: Int) -> Int:
    d = classify(amount)
    return d.code
"#;

fn ir_of(src: &str) -> corvid_ir::IrFile {
    let tokens = lex(src).expect("lex");
    let (file, parse_errors) = parse_file(&tokens);
    assert!(parse_errors.is_empty(), "parse errors: {parse_errors:?}");
    let resolved = resolve(&file);
    assert!(
        resolved.errors.is_empty(),
        "resolve errors: {:?}",
        resolved.errors
    );
    let checked = typecheck(&file, &resolved);
    assert!(
        checked.errors.is_empty(),
        "type errors: {:?}",
        checked.errors
    );
    lower(&file, &resolved, &checked)
}

fn test_tools_lib_path() -> PathBuf {
    corvid_test_paths::linked_test_tools_staticlib()
}

#[test]
fn native_prompt_struct_return_decodes_all_scalar_fields() {
    // Build the static-libs side-effect first so the override env
    // var is set before `build_native_to_disk` runs.
    let _ = test_tools_lib_path();

    let ir = ir_of(STRUCT_PROMPT_SRC);

    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("struct_prompt_return");
    let produced = build_native_to_disk(
        &ir,
        "struct_prompt_return",
        &bin_path,
        &[test_tools_lib_path().as_path()],
    )
    .expect("compile native binary");

    // Mock LLM reply: a JSON object matching the schema for
    // `Decision`. The decoder should read every field, the agent
    // should return d.code = 7, and stdout should contain "7".
    //
    // The String field "reason" exercises the refcount path on
    // scope-exit destructor — if the decoder mishandled the
    // CorvidString (e.g. forgot to retain it before storing in the
    // struct slot, or the destructor double-free'd it), the binary
    // would either crash or emit a leak warning.
    let mock_reply = r#"{"code":7,"confidence":0.95,"approved":true,"reason":"approved on policy"}"#;
    let mock_replies_json = serde_json::json!({ "classify": [mock_reply] }).to_string();

    let output = Command::new(&produced)
        .arg("100") // the Int amount param to the entry agent
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", mock_replies_json)
        .env("CORVID_MODEL", "mock-1")
        .output()
        .expect("run native binary");

    assert!(
        output.status.success(),
        "native run failed: status={:?}\nstdout={}\nstderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stdout_trimmed = stdout.trim();
    assert_eq!(
        stdout_trimmed, "7",
        "agent should return d.code = 7 from the decoded struct; got: {stdout_trimmed:?}",
    );
}

#[test]
fn native_entry_struct_return_prints_full_json() {
    // Phase 20n-C commit 5: the entry-boundary now accepts
    // `Type::Struct(_)` returns. The agent declares its return as
    // `Decision`, the binary's `main` calls the per-struct
    // `corvid_<Name>__<DefId>_to_json` encoder on the agent's
    // return value, and prints the resulting JSON via
    // `print_string`. The encoder iterates fields in source order
    // matching `IrType.fields`, so stdout should reflect the
    // declaration order: code, confidence, approved, reason.
    let _ = test_tools_lib_path();

    // Re-declare the source with an entry agent that returns the
    // struct directly, exercising the entry-boundary lift.
    let entry_struct_src = r#"
type Decision:
    code: Int
    confidence: Float
    approved: Bool
    reason: String

prompt classify(amount: Int) -> Decision:
    """Classify amount {amount}"""

agent run(amount: Int) -> Decision:
    return classify(amount)
"#;
    let ir = ir_of(entry_struct_src);

    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("entry_struct_return");
    let produced = build_native_to_disk(
        &ir,
        "entry_struct_return",
        &bin_path,
        &[test_tools_lib_path().as_path()],
    )
    .expect("compile native binary");

    let mock_reply =
        r#"{"code":13,"confidence":0.42,"approved":false,"reason":"declined"}"#;
    let mock_replies_json = serde_json::json!({ "classify": [mock_reply] }).to_string();

    let output = Command::new(&produced)
        .arg("100")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", mock_replies_json)
        .env("CORVID_MODEL", "mock-1")
        .output()
        .expect("run native binary");

    assert!(
        output.status.success(),
        "native run failed: status={:?}\nstdout={}\nstderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    // Stdout is the record's public JSON form, keys sorted as `to_json()`
    // writes them: what the interpreter prints for the same result.
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stdout_trimmed = stdout.trim();
    let expected = r#"{"approved":false,"code":13,"confidence":0.42,"reason":"declined"}"#;
    assert_eq!(
        stdout_trimmed, expected,
        "entry struct print should be the public JSON form; got: {stdout_trimmed:?}",
    );
}

#[test]
fn native_grounded_struct_prompt_return_attaches_attestation_then_unwraps() {
    // Phase 20n-C commit 6: `Grounded<Struct>` returns from prompts
    // wire the new `corvid_grounded_attest_struct` runtime bridge,
    // which keys the attestation by the struct's heap pointer in
    // the same `pointer_attestations` map used for
    // `Grounded<String>`. The agent's `unwrap g` is a codegen no-op
    // (the value is already the struct ptr), so the test asserts
    // the unwrapped value's field is observable end-to-end.
    let _ = test_tools_lib_path();

    let grounded_struct_src = r#"
type Decision:
    code: Int
    confidence: Float
    approved: Bool
    reason: String

prompt classify(amount: Int) -> Grounded<Decision>:
    """Classify amount {amount}"""

agent run(amount: Int) -> Int:
    g = classify(amount)
    d = g.unwrap_discarding_sources()
    return d.code
"#;
    let ir = ir_of(grounded_struct_src);

    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("grounded_struct_return");
    let produced = build_native_to_disk(
        &ir,
        "grounded_struct_return",
        &bin_path,
        &[test_tools_lib_path().as_path()],
    )
    .expect("compile native binary");

    let mock_reply = r#"{"code":42,"confidence":0.9,"approved":true,"reason":"verified"}"#;
    let mock_replies_json = serde_json::json!({ "classify": [mock_reply] }).to_string();

    let output = Command::new(&produced)
        .arg("100")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", mock_replies_json)
        .env("CORVID_MODEL", "mock-1")
        .output()
        .expect("run native binary");

    assert!(
        output.status.success(),
        "native run failed: status={:?}\nstdout={}\nstderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stdout_trimmed = stdout.trim();
    assert_eq!(
        stdout_trimmed, "42",
        "agent should unwrap the Grounded<Decision> and return d.code = 42; got: {stdout_trimmed:?}",
    );
}

/// Grounded reads GR-1: a field read from a grounded record carries the
/// record's sources natively too. Joining a grounded string needs its
/// attestation, so a string field read without one would fail here; the
/// number field is read the same way.
#[test]
fn native_fields_of_a_grounded_record_carry_its_sources() {
    let _ = test_tools_lib_path();
    let source = r#"
type Decision:
    code: Int
    confidence: Float
    approved: Bool
    reason: String

prompt classify(amount: Int) -> Grounded<Decision>:
    """Classify amount {amount}"""

agent run(amount: Int) -> String:
    g = classify(amount)
    if g.code > 40:
        return g.reason + "!"
    return "low"
"#;
    let ir = ir_of(source);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("grounded_fields");
    let produced = build_native_to_disk(&ir, "grounded_fields", &bin_path, &[test_tools_lib_path().as_path()])
        .expect("compile native binary");
    let mock_reply = r#"{"code":42,"confidence":0.9,"approved":true,"reason":"verified"}"#;
    let output = Command::new(&produced)
        .arg("100")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", serde_json::json!({ "classify": [mock_reply] }).to_string())
        .env("CORVID_MODEL", "mock-1")
        .output()
        .expect("run native binary");
    assert!(
        output.status.success(),
        "native run failed: status={:?}\nstdout={}\nstderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "verified!");
}

/// Grounded methods GM-2: a builtin method on a grounded value runs
/// natively and its result carries the value's sources. Joining a grounded
/// string needs its attestation, so the join after a method chain would
/// fail here without it. A method whose result is a boolean decides the
/// branch, and a grounded argument grounds a plain receiver's result.
#[test]
fn native_methods_on_a_grounded_value_keep_its_sources() {
    let _ = test_tools_lib_path();
    let source = r#"
type Decision:
    code: Int
    confidence: Float
    approved: Bool
    reason: String

prompt classify(amount: Int) -> Grounded<Decision>:
    """Classify amount {amount}"""

agent run(amount: Int) -> String:
    g = classify(amount)
    if g.reason.contains("veri"):
        shouted = g.reason.trim().to_upper() + "!"
        return "was NAME".replace("NAME", g.reason) + " / " + shouted
    return "no"
"#;
    let ir = ir_of(source);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("grounded_methods");
    let produced = build_native_to_disk(&ir, "grounded_methods", &bin_path, &[test_tools_lib_path().as_path()])
        .expect("compile native binary");
    let mock_reply = r#"{"code":42,"confidence":0.9,"approved":true,"reason":" verified "}"#;
    let output = Command::new(&produced)
        .arg("100")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", serde_json::json!({ "classify": [mock_reply] }).to_string())
        .env("CORVID_MODEL", "mock-1")
        // The grounded record is released: before GM-4a the ownership
        // analysis did not count a grounded record as a heap value, so
        // this program never freed it.
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .expect("run native binary");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "native run failed: status={:?}\nstdout={}\nstderr={stderr}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "was  verified  / VERIFIED!");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some(), "the leak detector reported: {stderr}");
    assert_eq!(count("ALLOCS="), count("RELEASES="), "every allocation is released: {stderr}");
}

/// Grounded methods GM-4a: a grounded number is a heap value in a native
/// binary. Arithmetic and comparisons on grounded numbers, a number field
/// of a grounded record, a grounded boolean deciding a branch, a grounded
/// number passed to an agent and shown to a prompt, and one returned by the
/// entry agent all compute what the interpreter computes. The collector
/// runs at every allocation and the leak detector counts, so a grounded
/// number read after it was freed, or never freed, fails here.
#[test]
fn native_grounded_numbers_compute_and_are_freed() {
    let _ = test_tools_lib_path();
    let source = r#"
effect retrieval:
    data: grounded

type Decision:
    code: Int
    confidence: Float
    approved: Bool
    reason: String

prompt classify(amount: Int) -> Grounded<Decision> uses retrieval:
    """Classify amount {amount}"""

prompt count(text: String) -> Grounded<Int> uses retrieval:
    """Count {text}"""

prompt label(total: Int) -> String:
    """Label {total}"""

agent doubled(n: Grounded<Int>) -> Grounded<Int>:
    return n + n

agent main(amount: Int) -> Grounded<Int>:
    g = classify(amount)
    first = count("a")
    second = count("b")
    total = first + second * 2 - g.code
    big = total > 10
    unused = first
    if big:
        ratio = g.confidence * 2.0
        if ratio > 1.5:
            if g.approved:
                if g.reason == " verified ":
                    if not (total == 0):
                        if label(total) == "fine":
                            return doubled(total) + amount
    return first
"#;
    let ir = ir_of(source);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("grounded_numbers");
    let produced = build_native_to_disk(&ir, "grounded_numbers", &bin_path, &[test_tools_lib_path().as_path()])
        .expect("compile native binary");
    let decision = r#"{"code":42,"confidence":0.9,"approved":true,"reason":" verified "}"#;
    let run = |counts: [&str; 2]| {
        let replies = serde_json::json!({ "classify": [decision], "count": counts, "label": ["fine"] });
        let output = Command::new(&produced)
            .arg("100")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
            .env("CORVID_MODEL", "mock-1")
            .env("CORVID_GC_TRIGGER", "1")
            .env("CORVID_DEBUG_ALLOC", "1")
            .output()
            .expect("run native binary");
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "native run failed: status={:?}\nstderr={stderr}", output.status.code());
        let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
        assert!(count("ALLOCS=").is_some(), "the leak detector reported: {stderr}");
        assert_eq!(count("ALLOCS="), count("RELEASES="), "every allocation is released: {stderr}");
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    };
    // 7 + 30 * 2 - 42 = 25, which is over 10: doubled, plus the amount.
    assert_eq!(run(["7", "30"]), "150");
    // 7 + 20 * 2 - 42 = 5: the first count is returned as it is.
    assert_eq!(run(["7", "20"]), "7");
}

/// Grounded methods GM-4c-1: a record field, a list and an `Option` hold a
/// grounded number as the heap value it is, and reading one back gives the
/// same value. The program stores grounded numbers in a list and a record,
/// appends a computed one, indexes, iterates, takes the list's first item
/// through another agent and matches the option. An approval takes a
/// grounded number (GM-4c-3). The collector runs at every allocation and
/// the leak detector counts.
#[test]
fn native_grounded_numbers_are_stored_in_records_lists_and_options() {
    let _ = test_tools_lib_path();
    let source = r#"
effect retrieval:
    data: grounded

prompt count(text: String) -> Grounded<Int> uses retrieval:
    """Count {text}"""

type Tally:
    label: String
    seen: Grounded<Int>

agent pick(counts: List<Grounded<Int>>) -> Option<Grounded<Int>>:
    return counts.first()

agent main(amount: Int) -> Int:
    first = count("a")
    second = count("b")
    counts = [first, second]
    counts.append(first + second)
    tally = Tally("reports", counts[1])
    total = tally.seen + counts[2]
    for n in counts:
        total = total + n
    approve Tallied(total)
    result = match pick(counts):
        Some(head) -> total + head
        None -> total
    return result.unwrap_discarding_sources()
"#;
    let ir = ir_of(source);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("grounded_number_storage");
    let produced = build_native_to_disk(&ir, "grounded_number_storage", &bin_path, &[test_tools_lib_path().as_path()])
        .expect("compile native binary");
    let output = Command::new(&produced)
        .arg("100")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", serde_json::json!({ "count": ["7", "30"] }).to_string())
        .env("CORVID_MODEL", "mock-1")
        // The approval is shown the grounded total as its number (GM-4c-3).
        .env("CORVID_APPROVE_AUTO", "1")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .expect("run native binary");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "native run failed: status={:?}\nstderr={stderr}", output.status.code());
    // The list is [7, 30, 37]. The record holds 30, plus 37, plus every
    // item (74), plus the first item (7).
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "148");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some(), "the leak detector reported: {stderr}");
    assert_eq!(count("ALLOCS="), count("RELEASES="), "every allocation is released: {stderr}");
}

/// A record reply that does not decode is retried as the prompt's
/// `with repair N` says, as on the interpreter; without it, one call is
/// all a prompt makes.
#[test]
fn native_prompt_struct_return_retries_on_decoder_failure_then_succeeds() {
    let _ = test_tools_lib_path();

    let source = STRUCT_PROMPT_SRC.replace(
        "prompt classify(amount: Int) -> Decision:\n",
        "prompt classify(amount: Int) -> Decision:\n    with repair 2\n",
    );
    assert_ne!(source, STRUCT_PROMPT_SRC, "the fixture declares `with repair 2`");
    let ir = ir_of(&source);

    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("struct_prompt_retry");
    let produced = build_native_to_disk(
        &ir,
        "struct_prompt_retry",
        &bin_path,
        &[test_tools_lib_path().as_path()],
    )
    .expect("compile native binary");

    // The first reply lacks the required `code` field and the second
    // `reason`, so each is refused with the missing field and repaired;
    // the third is well formed. Were a missing field not refused, the
    // record would hold a made-up value and the test would not see 11.
    let mock_replies_json = serde_json::json!({
        "classify": [
            r#"{"confidence":0.5,"approved":false,"reason":"no code field"}"#,
            r#"{"code":99,"confidence":0.5,"approved":false}"#,
            r#"{"code":11,"confidence":0.99,"approved":true,"reason":"third try"}"#,
        ]
    })
    .to_string();

    let output = Command::new(&produced)
        .arg("100")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", mock_replies_json)
        .env("CORVID_MODEL", "mock-1")
        .output()
        .expect("run native binary");

    assert!(
        output.status.success(),
        "native run with retries failed: status={:?}\nstdout={}\nstderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stdout_trimmed = stdout.trim();
    assert_eq!(
        stdout_trimmed, "11",
        "agent should return d.code = 11 from the third (well-formed) reply; got: {stdout_trimmed:?}",
    );
}

/// Untrusted text in a native binary. A `Tainted<String>` is a `String`
/// at run time, so native code lowers an operator or a method on one as on
/// the plain type (tainted methods TM-2), and the ownership analysis
/// counts it as the lowering does.
///
/// Three things this program once got wrong natively: a tainted text held
/// under two names was released twice; `+` on one was refused; and a
/// comparison of one compared the two addresses, so `copy == "  hello  "`
/// was false. The collector runs at every allocation and the leak detector
/// counts.
#[test]
fn native_tainted_text_is_released() {
    let _ = test_tools_lib_path();
    let source = r#"
effect web_content:
    data: untrusted

prompt fetch(url: String) -> String uses web_content:
    """Fetch {url}"""

agent main(amount: Int) -> Int:
    page = fetch("example")
    copy = page
    shout = page.trim().to_upper()
    both = shout + "!"
    if both == "HELLO!":
        if trusted(copy == "  hello  "):
            if trusted(page) == "  hello  ":
                return trusted(both.length())
    return 0
"#;
    let ir = ir_of(source);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("tainted_text");
    let produced = build_native_to_disk(&ir, "tainted_text", &bin_path, &[test_tools_lib_path().as_path()])
        .expect("compile native binary");
    let output = Command::new(&produced)
        .arg("1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", serde_json::json!({ "fetch": ["  hello  "] }).to_string())
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .expect("run native binary");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "native run failed: status={:?}\nstderr={stderr}", output.status.code());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "6");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some(), "the leak detector reported: {stderr}");
    assert_eq!(count("ALLOCS="), count("RELEASES="), "every allocation is released: {stderr}");
}

/// A `match` on a grounded number in a native binary. The number is read
/// out of its heap value and compared with each literal arm, a grounded
/// boolean picks between `true` and `false`, and a name an arm binds is
/// the grounded value itself, which an operator in the arm can use. The
/// collector runs at every allocation and the leak detector counts.
#[test]
fn native_match_on_a_grounded_number() {
    let _ = test_tools_lib_path();
    let source = r#"
effect retrieval:
    data: grounded

prompt count(text: String) -> Grounded<Int> uses retrieval:
    """Count {text}"""

prompt found(text: String) -> Grounded<Bool> uses retrieval:
    """Found {text}"""

agent size(n: Grounded<Int>) -> Int:
    return match n:
        0 -> 100
        7 -> 70
        _ -> 1

agent kept(n: Grounded<Int>) -> Grounded<Int>:
    return match n:
        0 -> n
        other -> other + n

agent main(amount: Int) -> Int:
    first = count("a")
    second = count("b")
    flag = found("c")
    yes = match flag:
        true -> 1
        false -> 0
    doubled = kept(second)
    return size(first) + size(second) + yes + doubled.unwrap_discarding_sources()
"#;
    let ir = ir_of(source);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("grounded_number_match");
    let produced = build_native_to_disk(&ir, "grounded_number_match", &bin_path, &[test_tools_lib_path().as_path()])
        .expect("compile native binary");
    let output = Command::new(&produced)
        .arg("1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", serde_json::json!({ "count": ["7", "30"], "found": ["true"] }).to_string())
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .expect("run native binary");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "native run failed: status={:?}\nstderr={stderr}", output.status.code());
    // 7 is the `70` arm, 30 falls to `1`, the flag is true, and 30 + 30.
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "132");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some(), "the leak detector reported: {stderr}");
    assert_eq!(count("ALLOCS="), count("RELEASES="), "every allocation is released: {stderr}");
}

/// An untrusted record and an untrusted list in a native binary. A field
/// of the record and each item of the list are untrusted values the
/// program handles like any other; at run time they are the plain record
/// and list. The collector runs at every allocation and the leak detector
/// counts.
#[test]
fn native_fields_and_loops_over_untrusted_values() {
    let _ = test_tools_lib_path();
    let source = r#"
effect web_content:
    data: untrusted

type Card:
    title: String
    votes: Int

prompt fetch_card(url: String) -> Card uses web_content:
    """Card {url}"""

prompt fetch_tags(url: String) -> List<String> uses web_content:
    """Tags {url}"""

agent main(amount: Int) -> Int:
    card = fetch_card("x")
    tags = fetch_tags("x")
    total = trusted(card.votes)
    for tag in tags:
        total = total + trusted(tag.length())
    total = total + trusted(tags[1].length())
    if trusted(card.title == "Hello"):
        total = total + 100
    return total
"#;
    let ir = ir_of(source);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("untrusted_fields_and_loops");
    let produced = build_native_to_disk(&ir, "untrusted_fields_and_loops", &bin_path, &[test_tools_lib_path().as_path()])
        .expect("compile native binary");
    let replies = serde_json::json!({ "fetch_card": [r#"{"title":"Hello","votes":3}"#], "fetch_tags": [r#"["ab","cde"]"#] });
    let output = Command::new(&produced)
        .arg("1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .expect("run native binary");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "native run failed: status={:?}\nstderr={stderr}", output.status.code());
    // 3 votes, tag lengths 2 and 3, the second tag's 3 again by index,
    // and 100 for the title.
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "111");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some(), "the leak detector reported: {stderr}");
    assert_eq!(count("ALLOCS="), count("RELEASES="), "every allocation is released: {stderr}");
}

/// A `for` over a grounded list gives each item the list's sources, as a
/// field read gives a field its record's: a text item is itself with the
/// sources, a number item is a grounded number made for the pass and
/// freed after it, and a loop that reads no item makes none.
#[test]
fn native_loop_over_a_grounded_list_grounds_each_item() {
    let _ = test_tools_lib_path();
    let source = r#"
effect retrieval:
    data: grounded

prompt find_tags(topic: String) -> Grounded<List<String>> uses retrieval:
    """Tags for {topic}"""

prompt find_sizes(topic: String) -> Grounded<List<Int>> uses retrieval:
    """Sizes for {topic}"""

agent main(amount: Int) -> Int:
    tags = find_tags("birds")
    total = tags.length()
    for tag in tags:
        letters = tag.length()
        total = total + letters
        for letter in tag:
            one = letter.length()
            total = total + one
    sizes = find_sizes("birds")
    for size in sizes:
        total = total + size
    passes = 0
    for size in sizes:
        passes = passes + 1
    second = tags[1]
    total = total + second.length()
    last = sizes[1]
    total = total + last
    return total.unwrap_discarding_sources() + passes + amount
"#;
    let ir = ir_of(source);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("grounded_list_loop");
    let produced = build_native_to_disk(&ir, "grounded_list_loop", &bin_path, &[test_tools_lib_path().as_path()])
        .expect("compile native binary");
    let replies = serde_json::json!({ "find_tags": [r#"["owl","raven","tit"]"#], "find_sizes": ["[10,20]"] });
    let output = Command::new(&produced)
        .arg("1000")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .expect("run native binary");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "native run failed: status={:?}\nstderr={stderr}", output.status.code());
    // 3 tags, 11 letters and each once more, sizes 30, 2 passes, the five
    // letters of the second tag and the last size read by index, and the
    // 1000 passed in.
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "1082");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some(), "the leak detector reported: {stderr}");
    assert_eq!(count("ALLOCS="), count("RELEASES="), "every allocation is released: {stderr}");
}

/// A `for` over a grounded list gives each item the list's sources, as a
/// field read gives a field its record's: a text item is itself with the
/// sources, a number item is a grounded number made for the pass and
/// freed after it, and a loop that reads no item makes none.
#[test]
fn native_loop_over_a_grounded_list_grounds_each_item() {
    let _ = test_tools_lib_path();
    let source = r#"
effect retrieval:
    data: grounded

prompt find_tags(topic: String) -> Grounded<List<String>> uses retrieval:
    """Tags for {topic}"""

prompt find_sizes(topic: String) -> Grounded<List<Int>> uses retrieval:
    """Sizes for {topic}"""

agent main(amount: Int) -> Int:
    tags = find_tags("birds")
    total = tags.length()
    for tag in tags:
        letters = tag.length()
        total = total + letters
        for letter in tag:
            one = letter.length()
            total = total + one
    sizes = find_sizes("birds")
    for size in sizes:
        total = total + size
    passes = 0
    for size in sizes:
        passes = passes + 1
    return total.unwrap_discarding_sources() + passes + amount
"#;
    let ir = ir_of(source);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("grounded_list_loop");
    let produced = build_native_to_disk(&ir, "grounded_list_loop", &bin_path, &[test_tools_lib_path().as_path()])
        .expect("compile native binary");
    let replies = serde_json::json!({ "find_tags": [r#"["owl","raven","tit"]"#], "find_sizes": ["[10,20]"] });
    let output = Command::new(&produced)
        .arg("1000")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .expect("run native binary");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "native run failed: status={:?}\nstderr={stderr}", output.status.code());
    // 3 tags, 11 letters and each once more, sizes 30, 2 passes, and the
    // 1000 passed in.
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "1057");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some(), "the leak detector reported: {stderr}");
    assert_eq!(count("ALLOCS="), count("RELEASES="), "every allocation is released: {stderr}");
}
