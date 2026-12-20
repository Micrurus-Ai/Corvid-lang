//! Slice 45b — end-to-end pins for place assignment.
//!
//! Two load-bearing semantics are pinned here through the full
//! driver pipeline (compile → interpret):
//!
//! 1. **Reference semantics.** Structs and lists are shared heap
//!    cells (the Phase 17 memory model): mutation through one
//!    binding is visible through every alias. `alias = w;
//!    alias.balance *= 2.0` doubles the balance `w` sees, and a
//!    list stored into a struct field remains THE SAME list — no
//!    copy-on-write, matching Python's object model.
//! 2. **Compound checked arithmetic.** The compound operator lives
//!    in the IR (never desugared into `target = target op value`)
//!    and reuses the interpreter's checked `eval_binop`.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn place_assignment_reference_semantics_and_compound_ops() {
    let source = r#"
type Wallet:
    balance: Float
    label: String

type Account:
    wallet: Wallet
    scores: List<Int>

agent main() -> String:
    w = Wallet(100.0, "start")
    w.balance = 250.0
    w.balance += 50.0
    w.label = "updated"

    xs = [10, 20, 30]
    xs[1] = 99
    xs[2] += 1

    acct = Account(w, xs)
    acct.wallet.balance -= 100.0
    acct.scores[0] = 7

    alias = w
    alias.balance *= 2.0

    n = 5
    n += 37

    check1 = w.balance
    check2 = xs[0] + xs[1] + xs[2]
    check3 = n
    if check1 == 400.0:
        if check2 == 137:
            if check3 == 42:
                return "ok"
    return "FAILED"
"#;
    let ir = compile_to_ir(source).expect("45b e2e source must compile");
    let runtime = Runtime::builder().build();
    let out = run_ir_with_runtime(&ir, None, vec![], &runtime)
        .await
        .expect("45b e2e program must run");
    match out {
        Value::String(s) => assert_eq!(
            s.as_ref(),
            "ok",
            "reference-semantics/compound checks failed inside the program"
        ),
        other => panic!("expected String, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn index_assignment_out_of_bounds_traps() {
    let source = r#"
agent main() -> Int:
    xs = [1, 2, 3]
    xs[9] = 5
    return xs[0]
"#;
    let ir = compile_to_ir(source).expect("source must compile");
    let runtime = Runtime::builder().build();
    let result = run_ir_with_runtime(&ir, None, vec![], &runtime).await;
    let err = result.expect_err("out-of-bounds store must trap");
    assert!(
        format!("{err:?}").contains("IndexOutOfBounds"),
        "expected an out-of-bounds trap, got {err:?}"
    );
}

/// A map's `Decimal` value grows with the operators a `Decimal` has, as a
/// local, a field and a list item do: `+=`, `-=` and `*=`, exactly.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_maps_decimal_value_grows_with_the_operators_a_decimal_has() {
    let source = r#"
agent main() -> String:
    totals: Map<String, Decimal> = {"ana": 10.00, "ben": 1.10}
    totals["ana"] += 2.20
    totals["ana"] -= 0.20
    totals["ben"] *= 3
    return totals["ana"].unwrap_or(0).to_string() + " " + totals["ben"].unwrap_or(0).to_string()
"#;
    let ir = compile_to_ir(source).unwrap_or_else(|errors| panic!("the program compiles: {errors:#?}"));
    let runtime = Runtime::builder().build();
    let result = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the program runs");
    match result {
        Value::String(s) => assert_eq!(s.as_ref(), "12.00 3.30"),
        other => panic!("expected String, got {other:?}"),
    }
}

/// A division on a `Decimal` is written with its rounding, so `/=` on a
/// map's `Decimal` value is refused with the error every other division
/// of a `Decimal` gets, and an operator a type does not have is written
/// as the source writes it, never by its name inside the compiler.
#[test]
fn an_operator_a_maps_value_does_not_have_is_refused_in_the_sources_words() {
    let divided = r#"
agent main() -> String:
    totals: Map<String, Decimal> = {"ana": 10.00}
    totals["ana"] /= 3
    return "x"
"#;
    let errors = format!("{:?}", compile_to_ir(divided).expect_err("a division in place is refused"));
    assert!(errors.contains("E0507") && errors.contains("must say how to round"), "{errors}");
    assert!(!errors.contains("Div="), "{errors}");

    let text = r#"
agent main() -> String:
    names: Map<String, String> = {"ana": "a"}
    names["ana"] -= "a"
    return "x"
"#;
    let errors = format!("{:?}", compile_to_ir(text).expect_err("text has no `-=`"));
    assert!(errors.contains("got `-=`"), "{errors}");
    assert!(!errors.contains("Sub="), "{errors}");
}
