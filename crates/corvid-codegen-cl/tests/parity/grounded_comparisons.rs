//! `==` and `!=` on grounded values other than numbers and text: two
//! grounded lists, a grounded `Option` read from a map by a grounded key,
//! and two grounded records a prompt answered. Each answers a grounded
//! boolean on both engines, and the built binary releases every value it
//! compared: the comparison borrows its operands, and the ownership
//! analysis counts them borrowed by the same rule
//! (`corvid_codegen_cl::lowering::compares_structurally`).

use super::{assert_no_leaks, entry_name, ir_of, test_tools_lib_path};
use corvid_codegen_cl::build_native_to_disk;
use corvid_runtime::{MockAdapter, ProgrammaticApprover, Runtime};
use std::sync::Arc;

const DECLARATIONS: &str = r#"
effect retrieval:
    data: grounded

type Shade:
    name: String
    warm: Bool

type Tally:
    label: String
    seen: Grounded<Int>

tool grounded_echo(s: String) -> Grounded<String> uses retrieval

prompt describe(ctx: Grounded<String>) -> Grounded<Shade>:
    "Describe {ctx}"
"#;

const SHADE: &str = r#"{"name": "red", "warm": true}"#;

/// The printed answer on each engine; the binary must leak nothing.
fn run_both(main: &str) -> (String, String) {
    let src = format!("{DECLARATIONS}{main}");
    let ir = ir_of(&src);
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("grounded_echo", |args| async move { Ok(args[0].clone()) })
        .llm(Arc::new(MockAdapter::new("mock-1").reply("describe", serde_json::from_str(SHADE).unwrap())))
        .default_model("mock-1")
        .build();
    let value = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .expect("interpreter run");
    let agent = ir.agents.iter().find(|agent| agent.name == entry_name(&ir)).expect("entry agent");
    let interpreted = corvid_vm::printed_result(&ir, agent, &value);

    let tmp = tempfile::tempdir().expect("tempdir");
    let produced = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let output = crate::native_command(&produced)
        .env("CORVID_DEBUG_ALLOC", "1")
        .env("CORVID_APPROVE_AUTO", "1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", SHADE)
        .env("CORVID_MODEL", "mock-1")
        .output()
        .expect("run compiled binary");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "the binary failed: {stderr}\nsrc=\n{src}");
    assert_no_leaks(&stderr, &src);
    (interpreted, String::from_utf8_lossy(&output.stdout).trim_end_matches(['\r', '\n']).to_string())
}

#[test]
fn comparing_grounded_lists_and_a_grounded_option_matches_the_interpreter() {
    let (interpreted, compiled) = run_both(
        r#"
agent main() -> String:
    a = grounded_echo("red green").split(" ")
    b = grounded_echo("red green").split(" ")
    c = grounded_echo("red blue").split(" ")
    same = a == b
    differ = a != c
    shades = {"red": "warm", "blue": "cool"}
    key = grounded_echo("red")
    found = shades[key]
    warm = found == Some("warm")
    return "same " + same.to_string() + " differ " + differ.to_string() + " warm " + warm.to_string() + " " + (a.length() + c.length()).to_string()
"#,
    );
    assert_eq!(interpreted, "same true differ true warm true 4");
    assert_eq!(compiled, interpreted);
}

#[test]
fn comparing_grounded_records_matches_the_interpreter() {
    let (interpreted, compiled) = run_both(
        r#"
agent main() -> String:
    ctx = grounded_echo("red")
    a = describe(ctx)
    b = describe(ctx)
    same = a == b
    differ = a != b
    return "same " + same.to_string() + " differ " + differ.to_string() + " " + a.name
"#,
    );
    assert_eq!(interpreted, "same true differ false red");
    assert_eq!(compiled, interpreted);
}

/// A list, a record and an `Option` that hold grounded numbers compare as
/// their numbers do, whatever the sources: `"red"` and `"tan"` were
/// retrieved apart, and their lengths are equal on both engines.
#[test]
fn values_holding_grounded_numbers_compare_by_their_numbers_on_both_engines() {
    let (interpreted, compiled) = run_both(
        r#"
agent main() -> String:
    a = grounded_echo("red").length()
    b = grounded_echo("blue").length()
    c = grounded_echo("tan").length()
    counts = [a, b]
    has = counts.contains(c)
    missing = [b, b].contains(a)
    same = counts == [c, b]
    differ = counts != [b, a]
    tallies = Tally("x", a) == Tally("x", c)
    kept = Some(a) == Some(b)
    middle = [a, b, c].slice(1, 3)
    sliced = middle == [b, c]
    names = [grounded_echo("red"), grounded_echo("blue")]
    named = names.contains(grounded_echo("blue"))
    return "sliced " + sliced.to_string() + " " + middle.length().to_string() + " named " + named.to_string() + " has " + has.to_string() + " missing " + missing.to_string() + " same " + same.to_string() + " differ " + differ.to_string() + " tallies " + tallies.to_string() + " kept " + kept.to_string()
"#,
    );
    assert_eq!(interpreted, "sliced true 2 named true has true missing false same true differ true tallies true kept false");
    assert_eq!(compiled, interpreted);
}

/// A list of grounded numbers reversed in place: the items change places,
/// and each keeps its number, as the interpreter's does.
#[test]
fn a_list_of_grounded_numbers_reverses_as_the_interpreter() {
    let (interpreted, compiled) = run_both(
        r#"
agent main() -> String:
    a = grounded_echo("red").length()
    b = grounded_echo("blue").length()
    c = grounded_echo("green").length()
    counts = [a, b, c]
    counts.reverse()
    return "first " + counts[0].to_string() + " last " + counts[2].to_string() + " same " + (counts == [c, b, a]).to_string() + " has " + counts.contains(b).to_string()
"#,
    );
    assert_eq!(interpreted, "first 5 last 3 same true has true");
    assert_eq!(compiled, interpreted);
}

/// A grounded number read from a field of a grounded record: a grounded
/// index made from a prompt's answer picks a record out of a plain list,
/// so the record carries the prompt's sources, and its `seen` field is a grounded number with its
/// own. The number read from the field carries its own sources, then the
/// record's, as the interpreter's does; `to_json` shows them. The binary
/// frees the number it made and the field it read.
#[test]
fn a_grounded_number_read_from_a_grounded_records_field_matches_the_interpreter() {
    let (interpreted, compiled) = run_both(
        r#"
type Kept:
    seen: Grounded<Int>

agent main() -> String:
    red = grounded_echo("red").length()
    shade = describe(grounded_echo("red"))
    pick = shade.name.length() - 2
    tallies = [Tally("first", red), Tally("second", red)]
    counted = tallies[pick]
    seen = counted.seen
    more = seen + 1
    return seen.to_string() + " " + more.to_string() + " " + Kept(seen).to_json()
"#,
    );
    let strip = |printed: &str| -> String {
        let (head, json) = printed.split_at(printed.find('{').unwrap_or_else(|| panic!("no JSON in {printed}")));
        let mut value: serde_json::Value = serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}: {json}"));
        fn without_times(value: &mut serde_json::Value) {
            match value {
                serde_json::Value::Object(fields) => {
                    fields.remove("timestamp_ms");
                    fields.values_mut().for_each(without_times);
                }
                serde_json::Value::Array(items) => items.iter_mut().for_each(without_times),
                _ => {}
            }
        }
        without_times(&mut value);
        format!("{head}{value}")
    };
    let (interpreted, compiled) = (strip(&interpreted), strip(&compiled));
    assert!(interpreted.starts_with("3 4 "), "{interpreted}");
    let field_first = interpreted.find("grounded_echo").expect("the field's own source");
    let record_after = interpreted.find(r#""derived","name":"sub""#).expect("the record's source, the subtraction that chose it");
    assert!(field_first < record_after, "the field's sources come first: {interpreted}");
    assert_eq!(compiled, interpreted);
}
