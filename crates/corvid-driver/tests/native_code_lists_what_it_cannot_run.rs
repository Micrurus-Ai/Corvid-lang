//! The list `corvid check --native` prints and the check `corvid run` and
//! `corvid build` make before a build are one scan: the list begins with
//! the check's own answer, in its words, and is empty exactly when the
//! check passes the program. Before, the check stopped at the first thing
//! native code cannot run, so an author learned of the second only after
//! removing the first (readiness 651).

use corvid_driver::{compile_to_ir, native_ability, native_refusals_in_words};
use std::path::Path;

const TWO_AGENTS: &str = r#"tool lookup(id: String) -> Int

agent price(id: String) -> Int:
    weights = {"k": [1.5]}
    return lookup(id)

agent main(id: String) -> Int:
    first = lookup(id)
    if lookup(id) > 2:
        second = {"k": [2.5]}
    return first + price(id)
"#;

const RUNS_AS_NATIVE_CODE: &str = "agent main(copies: Int) -> Int:\n    return copies * 2\n";

fn listed(source: &str) -> Vec<String> {
    let ir = compile_to_ir(source).expect("compile");
    native_refusals_in_words(&ir, Path::new("main.cor"), source)
}

#[test]
fn every_statement_native_code_cannot_run_is_listed_with_its_agent_and_line() {
    let listed = listed(TWO_AGENTS);
    let places: Vec<&str> = listed.iter().map(|said| &said[said.rfind(" (in `").expect("a place")..]).collect();
    assert_eq!(
        places,
        [" (in `price`, line 4)", " (in `price`, line 5)", " (in `main`, line 8)", " (in `main`, line 9)", " (in `main`, line 10)"],
        "{listed:#?}"
    );
    assert!(listed[0].starts_with("a `Map<String, List<Float>>` has `List<Float>` values"), "{listed:#?}");
    assert!(listed[1].starts_with("program calls tool `lookup`"), "{listed:#?}");
    assert!(listed[3].starts_with("program calls tool `lookup`"), "a refused condition does not hide its block: {listed:#?}");
    assert!(listed[4].starts_with("a `Map<String, List<Float>>`"), "{listed:#?}");
}

#[test]
fn the_list_begins_with_the_checks_own_answer_and_is_empty_when_the_check_passes() {
    for source in [TWO_AGENTS, RUNS_AS_NATIVE_CODE, "tool lookup(id: String) -> Int\nagent main(id: String) -> Int:\n    return lookup(id)\n"] {
        let ir = compile_to_ir(source).expect("compile");
        let listed = native_refusals_in_words(&ir, Path::new("main.cor"), source);
        match native_ability(&ir) {
            Ok(()) => assert!(listed.is_empty(), "the check passes it, and the list holds {listed:#?}"),
            Err(first) => assert!(listed[0].starts_with(&first.to_string()), "the check says `{first}` and the list begins {listed:#?}"),
        }
    }
}

#[test]
fn what_the_command_line_cannot_carry_is_listed_too() {
    let source = "agent main(sizes: Map<String, Int>) -> Int:\n    return 1\n";
    let listed = listed(source);
    assert!(!listed.is_empty(), "an entry agent that takes a map is refused by `corvid build`");
}

/// Three uses of a grounded number native code does not build, in one
/// agent. The list names each at its own line, once: the function written
/// in place is not named again under the agent the compiler lifts it into
/// (readiness 730). Before, the check named the first and stopped.
const THREE_GROUNDED_USES: &str = r#"tool grounded_echo(s: String) -> Grounded<Int>

agent main() -> Int:
    g = grounded_echo("4")
    items = [g, g]
    items.map(n -> n)
    if true:
        items.map(n -> n + 1)
    items.map(n -> n * 2)
    return 0
"#;

#[test]
fn every_use_of_a_grounded_number_native_code_cannot_build_is_listed_once() {
    let listed = listed(THREE_GROUNDED_USES);
    let grounded: Vec<&String> = listed.iter().filter(|said| said.contains("grounded number")).collect();
    let places: Vec<&str> = grounded.iter().map(|said| &said[said.rfind(" (in `").expect("a place")..]).collect();
    assert_eq!(places, [" (in `main`, line 6)", " (in `main`, line 8)", " (in `main`, line 9)"], "{listed:#?}");
    assert!(listed.iter().all(|said| !said.contains("__corvid_")), "no name the compiler made is shown: {listed:#?}");
}
