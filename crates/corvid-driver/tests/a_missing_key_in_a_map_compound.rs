//! Changing a map's value in place needs the key to be there. When it is
//! not, the program stops saying so in plain words: it is not a type
//! mismatch, and the message names the key and what to do.
//!
//! Assigning *through* a key (`m[k].field = v`, `m[k][i] = v`) is refused
//! by the checker, because reading `m[k]` is an `Option`, so only the
//! compound assignment reaches the interpreter with a key that may be
//! missing.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::Runtime;

async fn stopped(source: &str) -> String {
    let ir = compile_to_ir(source).unwrap_or_else(|errors| panic!("the program compiles: {errors:#?}"));
    let runtime = Runtime::builder().build();
    let error = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("a missing key stops the program");
    error.to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn growing_a_value_under_a_key_the_map_lacks_says_the_key_is_missing() {
    let said = stopped("agent main() -> Int:\n    counts = {\"ana\": 1}\n    counts[\"cy\"] += 1\n    return 0\n").await;
    assert!(said.contains("the map has no key \"cy\""), "{said}");
    assert!(said.contains("set it first"), "{said}");
    assert!(!said.contains("type mismatch"), "{said}");
}
