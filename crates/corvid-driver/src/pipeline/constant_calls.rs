//! Calcs evaluated at compile time (`docs/proposals/calcs-at-compile-time.md`).
//!
//! A `calc` only computes, so an expression made only of constants and
//! calls to calcs has one result, and the compiler can know it. This pass
//! finds each such expression in a lowered file and runs it on the
//! interpreter, under a step budget. One that fails every time it runs
//! (`share(100, 0)`, `Order(make_sku(5))` against a refinement) is a
//! compile error at the expression. One that needs more steps than the
//! budget is left for run time, with a note.
//!
//! The interpreter is the one that runs the program, so the compiler's
//! answer is the program's own. What this file decides is only which
//! expressions are constant, which failures are certain, and the budgets.

use crate::diagnostic::Diagnostic;
use corvid_ast::Span;
use corvid_ir::{for_each_agent_expr, for_each_child_expr as for_each_child, IrCallKind, IrExpr, IrExprKind, IrFile};
use corvid_resolve::DefId;
use corvid_types::BuiltinMethodKind;
use corvid_vm::{evaluate_constant, InterpErrorKind};
use std::collections::HashSet;

/// Steps one evaluation may use: one per expression evaluated.
const STEPS_PER_EVALUATION: u64 = 1_000_000;
/// Steps all of one file's evaluations may use together.
const STEPS_PER_FILE: u64 = 20_000_000;

/// What evaluating a file's constant expressions found.
#[derive(Default)]
pub(crate) struct ConstantFindings {
    /// Expressions that can never succeed.
    pub(crate) errors: Vec<Diagnostic>,
    /// Expressions left for run time because a budget was spent.
    pub(crate) notes: Vec<Diagnostic>,
}

/// Evaluate each largest constant expression of `ir`'s own file that
/// calls a calc. `source` is that file's text, quoted in the messages.
pub(crate) fn evaluate_constant_calls(ir: &IrFile, source: &str) -> ConstantFindings {
    // What runs a calc when it is evaluated: a calc, and a record or
    // variant type with a field refined by one, whose construction runs
    // the rule (calc refinements).
    let ruled = |fields: &[corvid_ir::IrField]| fields.iter().any(|field| field.refinement.as_ref().is_some_and(|r| r.calc().is_some()));
    let ruled_types = ir.types.iter().filter(|ty| ruled(&ty.fields) || ty.variants.iter().any(|variant| ruled(&variant.fields))).map(|ty| ty.id);
    let calcs: HashSet<DefId> = ir.agents.iter().filter(|agent| agent.pure_fn).map(|agent| agent.id).chain(ruled_types).collect();
    let mut findings = ConstantFindings::default();
    if calcs.is_empty() {
        return findings;
    }
    // Every constant expression that calls a calc, then only the largest:
    // one inside another is evaluated as part of it.
    // (Copied out: the walk lends each expression only for its visit.)
    let mut constant: Vec<IrExpr> = Vec::new();
    for agent in &ir.agents {
        // A module's own file reports what is in a module.
        if ir.agent_sources.contains_key(&agent.name) {
            continue;
        }
        for_each_agent_expr(agent, &mut |expr| {
            if constness(expr, &calcs) == Some(true) {
                constant.push(expr.clone());
            }
        });
    }
    constant.sort_by_key(|expr| (expr.span.start, std::cmp::Reverse(expr.span.end)));
    let mut largest: Vec<IrExpr> = Vec::new();
    for expr in constant {
        // Sorted by where each starts, widest first: one that ends inside
        // the last kept is inside it.
        if largest.last().is_none_or(|outer| expr.span.end > outer.span.end) {
            largest.push(expr);
        }
    }

    if largest.is_empty() {
        return findings;
    }
    // Nothing is attached: a calc cannot reach a tool or a model, and if
    // one did, the call would fail by name instead of being made.
    let runtime = corvid_runtime::Runtime::builder().build();
    let mut left = STEPS_PER_FILE;
    for (index, expr) in largest.iter().enumerate() {
        if left == 0 {
            findings.notes.push(note(
                expr.span,
                format!(
                    "this and the {} constant expression{} after it were not evaluated while compiling: the file's {STEPS_PER_FILE} steps are spent; they are evaluated when run",
                    largest.len() - index - 1,
                    if largest.len() - index - 1 == 1 { "" } else { "s" }
                ),
            ));
            break;
        }
        let (outcome, used) = evaluate_constant(ir, expr, &runtime, STEPS_PER_EVALUATION.min(left));
        left = left.saturating_sub(used);
        let Err(error) = outcome else { continue };
        let shown = quoted(source, expr.span);
        match &error.kind {
            InterpErrorKind::StepLimit => findings.notes.push(note(
                expr.span,
                format!("`{shown}` was not evaluated while compiling: it needs more than {STEPS_PER_EVALUATION} steps, or nests calls too deep; it is evaluated when run"),
            )),
            // A `Float` operation with no finite answer stops the run, new
            // in 0.2.7: a warning for the period `docs/stability.md` gives,
            // where an older fault is an error.
            // The checker's warning for constant `Float` arithmetic, so one
            // code and one wording say it.
            InterpErrorKind::FloatArithmetic(fault) => {
                let warning = corvid_types::TypeWarningKind::FloatArithmeticAlwaysStops { reason: format!("`{shown}` reaches {fault}") };
                findings.notes.push(Diagnostic {
                    origin: None,
                    span: expr.span,
                    message: warning.message(),
                    hint: where_it_fails(source, expr.span, error.span),
                    code: warning.code(),
                });
            }
            kind if fails_every_time(kind) => findings.errors.push(Diagnostic {
                origin: None,
                span: expr.span,
                message: format!(
                    "`{shown}` can never succeed: {}",
                    match &error.kind {
                        // The fault's own words, without the run's prefix.
                        InterpErrorKind::Arithmetic(fault) => fault.clone(),
                        other => other.to_string(),
                    }
                ),
                hint: where_it_fails(source, expr.span, error.span),
                code: "E0269",
            }),
            // Anything else says the evaluation could not be done here,
            // not that the program is wrong: left for run time, silently.
            _ => {}
        }
    }
    findings
}

/// Whether an evaluation that ended with `kind` ends that way every time
/// it runs. Any other error says only that it could not be done here.
fn fails_every_time(kind: &InterpErrorKind) -> bool {
    matches!(
        kind,
        InterpErrorKind::Arithmetic(_)
            | InterpErrorKind::RefinementViolated { .. }
            | InterpErrorKind::RuleRefused { .. }
            | InterpErrorKind::ArgumentOutOfRange { .. }
            | InterpErrorKind::IndexOutOfBounds { .. }
            | InterpErrorKind::MissingMapKey { .. }
    )
}

/// Mark each calc rule on a text field that refuses the empty text `""`,
/// found by running the rule on it, as the program would. A form draws
/// that field `required`, so the browser refuses what the server would
/// and nothing more. A rule that does not finish within the budget is
/// left unmarked; the server still decides.
pub(crate) fn mark_rules_that_refuse_empty_text(ir: &mut IrFile) {
    // Each calc that rules a text field, once, with where it is named.
    let mut rules: Vec<(DefId, Span)> = Vec::new();
    for fields in ir.types.iter().flat_map(|ty| std::iter::once(&ty.fields).chain(ty.variants.iter().map(|variant| &variant.fields))) {
        for field in fields.iter().filter(|field| field.ty == corvid_types::Type::String) {
            if let Some(rule) = field.refinement.as_ref().and_then(corvid_ast::Refinement::calc) {
                rules.extend(rule.def_id.map(|id| (DefId(id), rule.span)));
            }
        }
    }
    if rules.is_empty() {
        return;
    }
    rules.sort_by_key(|(id, span)| (id.0, span.start));
    rules.dedup_by_key(|(id, _)| *id);
    let runtime = corvid_runtime::Runtime::builder().build();
    let mut left = STEPS_PER_FILE;
    let mut refusing: HashSet<DefId> = HashSet::new();
    for (calc, span) in rules {
        let Some(name) = ir.agents.iter().find(|agent| agent.id == calc).map(|agent| agent.name.clone()) else { continue };
        if left == 0 {
            break;
        }
        let empty = IrExpr { kind: IrExprKind::Literal(corvid_ir::IrLiteral::String(String::new())), ty: corvid_types::Type::String, span };
        let call = IrExpr {
            kind: IrExprKind::Call { kind: IrCallKind::Agent { def_id: calc }, callee_name: name, args: vec![empty] },
            ty: corvid_types::Type::Bool,
            span,
        };
        let (outcome, used) = evaluate_constant(ir, &call, &runtime, STEPS_PER_EVALUATION.min(left));
        left = left.saturating_sub(used);
        let refuses = match outcome {
            Ok(corvid_vm::Value::Bool(admits)) => !admits,
            Err(error) => fails_every_time(&error.kind),
            Ok(_) => false,
        };
        if refuses {
            refusing.insert(calc);
        }
    }
    let mark = |fields: &mut [corvid_ir::IrField]| {
        for field in fields.iter_mut().filter(|field| field.ty == corvid_types::Type::String) {
            if let Some(corvid_ast::Refinement::Calc(rule)) = &mut field.refinement {
                rule.refuses_empty_text = rule.def_id.is_some_and(|id| refusing.contains(&DefId(id)));
            }
        }
    };
    for ty in &mut ir.types {
        mark(&mut ty.fields);
        for variant in &mut ty.variants {
            mark(&mut variant.fields);
        }
    }
}

/// Whether `expr` is made only of constants, and if so whether it calls
/// a calc: `None` when something in it is known only when run.
fn constness(expr: &IrExpr, calcs: &HashSet<DefId>) -> Option<bool> {
    let calls_calc = match &expr.kind {
        IrExprKind::Literal(_) | IrExprKind::OptionNone => false,
        IrExprKind::Call { kind: IrCallKind::Agent { def_id }, .. } => {
            if !calcs.contains(def_id) {
                return None;
            }
            true
        }
        IrExprKind::Call { kind: IrCallKind::StructConstructor { def_id } | IrCallKind::EnumConstructor { def_id, .. }, .. } => calcs.contains(def_id),
        // Builtin methods are pure. The few that read who is calling, or
        // are built to be slow, are never evaluated here.
        IrExprKind::BuiltinMethod { kind, .. } => {
            if matches!(
                kind,
                BuiltinMethodKind::CallerToken
                    | BuiltinMethodKind::SecretVerifyPassword
                    | BuiltinMethodKind::SecretDecodeBase64After
                    | BuiltinMethodKind::RouteForm
                    | BuiltinMethodKind::RouteAddress
                    | BuiltinMethodKind::ActionForm
                    | BuiltinMethodKind::ActionButton
                    | BuiltinMethodKind::BrowserFields
            ) {
                return None;
            }
            false
        }
        IrExprKind::BinOp { .. }
        | IrExprKind::WrappingBinOp { .. }
        | IrExprKind::UnOp { .. }
        | IrExprKind::WrappingUnOp { .. }
        | IrExprKind::FieldAccess { .. }
        | IrExprKind::Index { .. }
        | IrExprKind::List { .. }
        | IrExprKind::ResultOk { .. }
        | IrExprKind::ResultErr { .. }
        | IrExprKind::OptionSome { .. } => false,
        // A name, a call into the world, and every other form.
        _ => return None,
    };
    let mut inside = Some(calls_calc);
    for_each_child(expr, &mut |child| {
        inside = match (inside, constness(child, calcs)) {
            (Some(a), Some(b)) => Some(a || b),
            _ => None,
        };
    });
    inside
}

fn note(span: Span, message: String) -> Diagnostic {
    Diagnostic { origin: None, span, message, hint: None, code: "W0213" }
}

/// The expression as written, on one line, cut when long.
fn quoted(source: &str, span: Span) -> String {
    let text = source.get(span.start..span.end.min(source.len())).unwrap_or("this expression");
    let one_line = on_one_line(text);
    if one_line.chars().count() <= 80 {
        return one_line;
    }
    format!("{}...", one_line.chars().take(77).collect::<String>())
}

/// `text` with each run of spaces and line breaks between its tokens made
/// one space, and every string literal kept as written: `order("   ")`
/// is quoted with its three spaces, the value the error is about.
fn on_one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.trim();
    while let Some(c) = rest.chars().next() {
        if c == '"' {
            // A string literal, `"""` or `"`, up to and with its close.
            let (open, close) = if rest.starts_with("\"\"\"") { (3, "\"\"\"") } else { (1, "\"") };
            let body = &rest[open..];
            let mut end = body.len();
            let mut escaped = false;
            for (at, ch) in body.char_indices() {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if body[at..].starts_with(close) {
                    end = at + close.len();
                    break;
                }
            }
            let literal_end = open + end;
            out.push_str(&rest[..literal_end]);
            rest = &rest[literal_end..];
        } else if c.is_whitespace() {
            out.push(' ');
            rest = rest.trim_start();
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::on_one_line;

    /// Spaces between tokens are made one; a string literal's own are
    /// kept, escaped quotes and all.
    #[test]
    fn a_quoted_expression_keeps_its_string_literals_as_written() {
        assert_eq!(on_one_line("order(\"   \",\n        5)"), "order(\"   \", 5)");
        assert_eq!(on_one_line("  f( \"a  \\\"  b\" ,  2 )  "), "f( \"a  \\\"  b\" , 2 )");
        assert_eq!(on_one_line("f(\"\"\"two  spaces\"\"\",   1)"), "f(\"\"\"two  spaces\"\"\", 1)");
        assert_eq!(on_one_line("f(\"unclosed   text"), "f(\"unclosed   text");
    }
}

/// Where inside a calc the evaluation stopped, when it is not the
/// expression itself: the line, and what is written there.
fn where_it_fails(source: &str, expression: Span, failure: Span) -> Option<String> {
    if failure.start >= expression.start && failure.end <= expression.end {
        return None;
    }
    let line_start = source.get(..failure.start)?.rfind('\n').map_or(0, |at| at + 1);
    let line = source.get(line_start..)?.lines().next()?.trim();
    let number = source.get(..failure.start)?.matches('\n').count() + 1;
    Some(format!("it stops at line {number}: `{line}`"))
}
