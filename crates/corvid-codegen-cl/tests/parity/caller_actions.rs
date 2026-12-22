//! A program that declares an action taking a `Caller` runs the same on
//! both tiers. The action holds its caller against its `requires` on
//! entry; a program started from `main` has no caller to give it, since a
//! command line cannot carry one and source cannot build one, so the rest
//! of the program runs as it does in the interpreter. A library, whose
//! catalog calls any agent with arguments its host writes, still refuses.

use super::{assert_parity, ir_of};

const DESK: &str = "identity staff:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed(\"desk\")
    roles:
        reviewer: \"desk.use\"

action close_ticket(id: Int, by: Caller) -> Int requires permission(\"desk.use\"):
    return id

calc doubled(n: Int) -> Int:
    return n * 2

";

#[test]
fn a_program_with_an_action_that_takes_a_caller_runs_the_same_on_both_tiers() {
    assert_parity(&format!("{DESK}agent main() -> Int:\n    return doubled(21)\n"), 42);
}

#[test]
fn a_library_with_an_action_that_takes_a_caller_is_still_refused() {
    let ir = ir_of(&format!("{DESK}pub extern \"c\"\nagent answer() -> Int:\n    return doubled(21)\n"));
    let dir = tempfile::tempdir().unwrap();
    let refused = corvid_codegen_cl::compile_to_object(&ir, "desk", &dir.path().join("desk.o"), None, None, None, true)
        .expect_err("a library's host could name any caller");
    assert!(refused.to_string().contains("`close_ticket` takes a Caller"), "{refused}");
}
