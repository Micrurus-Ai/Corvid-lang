//! `@budget` adds worst cases exactly at compile time (exact money EM-3):
//! a $0.30 budget admits three $0.10 calls and refuses a fourth. Added as
//! floats, three $0.10 calls are 0.30000000000000004, and the checker
//! refused a program that was within its budget.

use corvid_driver::compile_to_ir;

fn program(calls: usize) -> String {
    let body: String = (0..calls).map(|i| format!("    step{i} = lookup(\"q\")\n")).collect();
    format!(
        "effect paid_lookup:\n    cost: $0.10\n\n\
         tool lookup(q: String) -> String uses paid_lookup\n\n\
         @budget($0.30)\nagent main() -> Int uses paid_lookup:\n{body}    return 0\n"
    )
}

fn budget_errors(calls: usize) -> Vec<String> {
    match compile_to_ir(&program(calls)) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).filter(|m| m.contains("cost")).collect(),
    }
}

#[test]
fn three_ten_cent_calls_fit_a_thirty_cent_budget_exactly() {
    assert_ne!(0.1_f64 + 0.1 + 0.1, 0.3, "the float sum this replaces is past the budget");
    assert_eq!(budget_errors(3), Vec::<String>::new(), "$0.30 is exactly the worst case");
}

#[test]
fn a_fourth_call_is_refused_and_named_in_exact_dollars() {
    let errors = budget_errors(4);
    assert!(
        errors.iter().any(|m| m.contains("$0.300") && m.contains("$0.400")),
        "the budget and the worst case, exactly: {errors:#?}"
    );
}

#[test]
fn an_amount_written_to_the_millionth_of_a_cent_is_kept() {
    let source = program(1).replace("$0.10", "$0.00000015").replace("@budget($0.30)", "@budget($0.0000001)");
    let errors = match compile_to_ir(&source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    };
    assert!(
        errors.iter().any(|m| m.contains("$0.00000015")),
        "a small cost is shown with every digit, never as $0.000: {errors:#?}"
    );
}
