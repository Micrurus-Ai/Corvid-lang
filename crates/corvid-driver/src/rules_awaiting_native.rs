//! Built-in rules the interpreter holds and native code does not check
//! yet, so `corvid run` keeps a program that declares one on the
//! interpreter.
//!
//! Native code refuses to build a rule it cannot check
//! (`corvid_codegen_cl`'s refinement check), which is what stops
//! `corvid build` from making a program that keeps a value unchecked.
//! `corvid run` builds too, when it can, and without this it would stop
//! on that refusal, a message that ends "run it with `corvid run`". So
//! `corvid run` asks here first and runs such a program on the
//! interpreter, saying why.
//!
//! One rule is listed: a range on a `Decimal`
//! (`docs/proposals/an-amount-the-page-cannot-show.md`). The entry goes
//! when native code checks it, in the same pull request.

use corvid_ast::Refinement;
use corvid_ir::IrFile;

/// Why `ir` runs on the interpreter for a rule native code does not check
/// yet, naming the first such rule; `None` when it declares none.
pub(crate) fn rule_awaiting_native(ir: &IrFile) -> Option<String> {
    let fields = ir.types.iter().flat_map(|ty| ty.fields.iter().chain(ty.variants.iter().flat_map(|variant| variant.fields.iter()))).map(|field| &field.refinement);
    let params = ir
        .agents
        .iter()
        .flat_map(|agent| agent.params.iter())
        .chain(ir.tools.iter().flat_map(|tool| tool.params.iter()))
        .chain(ir.prompts.iter().flat_map(|prompt| prompt.params.iter()))
        .map(|param| &param.refinement);
    fields
        .chain(params)
        .flatten()
        .find(|rule| matches!(rule, Refinement::DecimalBetween { .. }))
        .map(|rule| format!("native code does not check the rule `{}` on a `Decimal` yet", rule.describe()))
}

#[cfg(test)]
mod tests {
    use super::rule_awaiting_native;
    use crate::compile_to_ir;

    fn asked(source: &str) -> Option<String> {
        rule_awaiting_native(&compile_to_ir(source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}")))
    }

    #[test]
    fn a_range_on_a_decimal_keeps_a_program_on_the_interpreter() {
        let said = Some("native code does not check the rule `between(0.01, 100000)` on a `Decimal` yet".to_string());
        assert_eq!(asked("type Invoice:\n    amount: Decimal where between(0.01, 100000)\n\nagent main() -> Int:\n    return 1\n"), said);
        assert_eq!(asked("agent pay(amount: Decimal where between(0.01, 100000)) -> Decimal:\n    return amount\n\nagent main() -> Int:\n    return 1\n"), said);
        assert_eq!(asked("type Step:\n    | Pay(amount: Decimal where between(0.01, 100000))\n    | Wait\n\nagent main() -> Int:\n    return 1\n"), said);
        // Whole bounds on a `Decimal` are the same rule.
        assert_eq!(
            asked("type Invoice:\n    tip: Decimal where between(0, 50)\n\nagent main() -> Int:\n    return 1\n"),
            Some("native code does not check the rule `between(0, 50)` on a `Decimal` yet".to_string())
        );
    }

    #[test]
    fn a_rule_native_code_checks_asks_nothing() {
        assert_eq!(asked("type Search:\n    query: String where len_between(1, 80) and not_blank\n    limit: Int where between(1, 50)\n\nagent main() -> Int:\n    return 1\n"), None);
    }
}
