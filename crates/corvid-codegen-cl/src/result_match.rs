//! Pattern and operand shapes supported by native Option and Result matches.
use corvid_ir::{IrExpr, IrExprKind, IrLiteral, IrMatchArm, IrPattern};
use corvid_types::Type;

fn pattern_supported(p: &IrPattern) -> bool {
    match p {
        IrPattern::Wildcard | IrPattern::Bind { .. } | IrPattern::None_ => true,
        // A number, a boolean or a text literal, compared with the value:
        // `0 -> ...`, `0.5 -> ...`, `"urgent" -> ...`, `Some(0) -> ...`.
        // An exact decimal or a duration is compared by its type's own
        // equality, as `==` compares two of them: `2.5` matches `2.50`,
        // and `90 seconds` matches a minute and a half.
        IrPattern::Literal(
            IrLiteral::Int(_) | IrLiteral::Float(_) | IrLiteral::Bool(_) | IrLiteral::String(_) | IrLiteral::Decimal(_) | IrLiteral::Duration(_),
        ) => true,
        IrPattern::Some_(p) | IrPattern::Ok_(p) | IrPattern::Err_(p) => pattern_supported(p),
        IrPattern::Variant { args, .. } => args.iter().all(pattern_supported),
        _ => false,
    }
}

fn operand_supported(expr: &IrExpr) -> bool {
    match &expr.kind {
        IrExprKind::Literal(IrLiteral::Nothing) => false,
        IrExprKind::Local { .. } | IrExprKind::Literal(_) => true,
        IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } => {
            operand_supported(operand)
        }
        // An operator whose result is a grounded number (GM-4a) reads its
        // operands' sources from names. In an arm nothing binds them for
        // it, so each operand is already a name or a literal.
        IrExprKind::BinOp { left, right, .. } | IrExprKind::WrappingBinOp { left, right, .. } if crate::grounded_operator(expr) => {
            [left, right].into_iter().all(|operand| matches!(operand.kind, IrExprKind::Local { .. } | IrExprKind::Literal(_)))
        }
        // Text joined to grounded text releases each operand it owns before
        // it gives the joined value, as a join of plain text does:
        // `Ok(reply) -> "answer: " + reply` with `reply` grounded.
        IrExprKind::BinOp { op, left, right } | IrExprKind::WrappingBinOp { op, left, right }
            if (matches!(left.ty, Type::Int | Type::Float) && matches!(right.ty, Type::Int | Type::Float))
                || (left.ty == Type::String && right.ty == Type::String)
                || crate::requires_grounded_string_concat(*op, &left.ty, &right.ty)
                || crate::decimal_methods::is_decimal_binary(*op, &left.ty, &right.ty)
                || crate::time_methods::time_binary(*op, &left.ty, &right.ty).is_some()
                || crate::currency_methods::currency_binary(*op, &left.ty, &right.ty).is_some()
                || crate::bytes_methods::bytes_binary(*op, &left.ty, &right.ty).is_some()
                || (matches!(op, corvid_ast::BinaryOp::Eq | corvid_ast::BinaryOp::NotEq)
                    && (matches!(crate::text_scalar::scalar_of(&left.ty), Type::Secret) || matches!(left.ty, Type::DbHandle | Type::JsonValue | Type::JsonBuilder))) => {
                operand_supported(left) && operand_supported(right)
            }
        IrExprKind::Index { target, index } => operand_supported(target) && operand_supported(index),
        // `Err(problem) -> problem.message`: a record field read.
        IrExprKind::FieldAccess { target, .. } => operand_supported(target),
        // A method lowers in an arm as anywhere: whether native code runs
        // it is asked of the method itself, where the program is checked
        // (`native_ability`) and where it is lowered, and each method
        // releases the reference an arm's read of a name takes.
        IrExprKind::BuiltinMethod { receiver, args, .. } => operand_supported(receiver) && args.iter().all(operand_supported),
        // A function written in place lowers in an arm as anywhere, once
        // its body is lifted into a call of an agent of its own: the
        // closure takes its own reference to each name it holds.
        IrExprKind::Lambda { body, .. } => {
            crate::native_function_type(&expr.ty, crate::NativeTypeQuestion::Lowering) && crate::native_lambda_locals(body).is_some()
        }
        // A tool or prompt call lowers in an arm as anywhere: each call
        // releases its own temporaries before it returns, so nothing it
        // allocates outlives the arm that made it.
        IrExprKind::Call {
            kind: corvid_ir::IrCallKind::Agent { .. }
                | corvid_ir::IrCallKind::StructConstructor { .. }
                | corvid_ir::IrCallKind::EnumConstructor { .. }
                | corvid_ir::IrCallKind::Tool { .. }
                | corvid_ir::IrCallKind::Prompt { .. },
            args,
            ..
        } => args.iter().all(operand_supported),
        // A call through a function value gives each argument to the code
        // behind it, so nothing it was passed outlives the arm either.
        // A function that is not a name is the call's first argument, so
        // it is held to the same rule as the others.
        IrExprKind::Call { kind: corvid_ir::IrCallKind::ClosureLocal { signature, .. } | corvid_ir::IrCallKind::ClosureValue { signature }, args, .. } => {
            crate::native_function_type(signature, crate::NativeTypeQuestion::Lowering) && args.iter().all(operand_supported)
        }
        // A call the expansion marked checked means exactly that call; the
        // pending test, `not` and `and` on it, and the unwind value are
        // what the expansion adds around a guard that can fail.
        IrExprKind::Outage(corvid_ir::IrOutage::Checked(call)) => operand_supported(call),
        IrExprKind::Outage(corvid_ir::IrOutage::Pending | corvid_ir::IrOutage::Unwind) => true,
        // A record built with named fields takes each value it is given
        // and reads its spread as a field read reads its record; a table
        // call borrows what it is given and releases its own temporaries
        // before it returns. So nothing either makes outlives the arm:
        // `Some(card) -> Card.save(Card { column: to, ..card })`.
        IrExprKind::StructLiteral { fields, spread, .. } => {
            fields.iter().all(|(_, value)| operand_supported(value)) && spread.as_deref().is_none_or(operand_supported)
        }
        IrExprKind::TableOp { args, .. } => args.iter().all(operand_supported),
        // A list literal takes each item it is given, as a record built
        // with named fields takes its values, so nothing it makes outlives
        // the arm: `Err(scored) -> [named, scored]`.
        IrExprKind::List { items } => items.iter().all(operand_supported),
        // `Ok(...)`, `Err(...)` and `Some(...)` take their value as a
        // constructor takes its arguments: `None -> Err(Deleted)`.
        IrExprKind::ResultOk { inner } | IrExprKind::ResultErr { inner } | IrExprKind::OptionSome { inner } => operand_supported(inner),
        IrExprKind::OptionNone => true,
        // A grounded value handed where a plain one is wanted takes the
        // value and gives back what it holds, releasing any holder:
        // `Some(tasks) -> Ok(add_planned(tasks))` with `tasks` grounded.
        IrExprKind::UnwrapGrounded { value } => operand_supported(value),
        IrExprKind::BinOp { op: corvid_ast::BinaryOp::And | corvid_ast::BinaryOp::Or, left, right }
            if left.ty == Type::Bool && right.ty == Type::Bool =>
        {
            operand_supported(left) && operand_supported(right)
        }
        // A `match` in an arm, which a chained `if ... else` is
        // (`"small" if n < 10 else "medium" if n < 100 else "large"`):
        // it is lowered as any `match` is, and releases its own subject
        // before it gives its value, so nothing it makes outlives the arm.
        IrExprKind::Match { scrutinee, arms } => operand_supported(scrutinee) && supports_match(&scrutinee.ty, arms),
        // A map literal takes each key and value it is given, as a list
        // literal takes its items: `Some(name) -> {name: count}`.
        IrExprKind::MapLiteral { keys, values } => keys.iter().chain(values).all(operand_supported),
        _ => false,
    }
}

pub fn supports_match(ty: &Type, arms: &[IrMatchArm]) -> bool {
    // A grounded number or boolean is read out of its heap value and
    // compared like a plain one; a name an arm binds is the grounded value.
    let grounded_number = crate::grounded_scalar(ty);
    // A grounded `Option` is tested for `None` or `Some`, and `Some` binds
    // its payload grounded by the option's sources (GO-1b). A pattern
    // inside `Some(...)` that binds no name, such as a literal, tests the
    // plain payload. One that names a value inside another pattern is not
    // built: the value would need the option's sources.
    let grounded_option = crate::grounded_option(ty);
    if grounded_option
        && !arms.iter().all(|arm| match &arm.pattern {
            IrPattern::Wildcard | IrPattern::Bind { .. } | IrPattern::None_ => true,
            IrPattern::Some_(inner) => matches!(**inner, IrPattern::Wildcard | IrPattern::Bind { .. }) || binds_nothing(inner),
            _ => false,
        })
    {
        return false;
    }
    (grounded_number
        || grounded_option
        // A `FailureKind` is matched as the sum type it is rewritten into
        // before lowering (`failure_record`), as a `Conflict` is; the driver
        // asks before that rewrite and the backend after, and both agree.
        || matches!(ty, Type::Option(_) | Type::Result(_, _) | Type::Struct(_) | Type::ImportedStruct(_) | Type::Conflict(_, _) | Type::FailureKind | Type::Int | Type::Float | Type::Bool | Type::String | Type::Decimal | Type::Duration))
        && !arms.is_empty()
        && arms.iter().all(|arm| {
            pattern_supported(&arm.pattern)
                && arm.guard.as_ref().map_or(true, operand_supported)
                && operand_supported(&arm.body)
        })
}

/// Whether `pattern` binds no name.
fn binds_nothing(pattern: &IrPattern) -> bool {
    let mut bound = Vec::new();
    pattern.bound_locals(&mut bound);
    bound.is_empty()
}

/// How an arm's pattern is written, for a message: `Err(...)`, `None`, `_`.
fn pattern_words(pattern: &IrPattern) -> &'static str {
    match pattern {
        IrPattern::Wildcard => "_",
        IrPattern::Bind { .. } => "a name",
        IrPattern::None_ => "None",
        IrPattern::Some_(_) => "Some(...)",
        IrPattern::Ok_(_) => "Ok(...)",
        IrPattern::Err_(_) => "Err(...)",
        IrPattern::Literal(_) => "a literal",
        IrPattern::Variant { .. } => "a variant",
        _ => "a pattern",
    }
}

/// What in `expr` an arm cannot hold, in words: the innermost such
/// expression, so the message names the call and not the sum it sits in.
/// `None` when the arm can hold all of it.
fn unsupported_words(expr: &IrExpr) -> Option<&'static str> {
    if operand_supported(expr) {
        return None;
    }
    let mut inner = None;
    corvid_ir::for_each_child_expr(expr, &mut |child| {
        if inner.is_none() {
            inner = unsupported_words(child);
        }
    });
    Some(inner.unwrap_or_else(|| expression_words(expr)))
}

/// What that expression is, in the words its author would use.
fn expression_words(expr: &IrExpr) -> &'static str {
    use corvid_ir::IrCallKind;
    match &expr.kind {
        IrExprKind::Call { kind: IrCallKind::ClosureLocal { .. } | IrCallKind::ClosureValue { .. }, .. } => "calls a function passed as a value",
        IrExprKind::Lambda { .. } => "writes a function in place",
        IrExprKind::Call { .. } => "makes a call",
        IrExprKind::Match { .. } => "holds another `match`",
        IrExprKind::TryPropagate { .. } => "passes a failure on with `?`",
        IrExprKind::Literal(IrLiteral::Nothing) => "gives nothing",
        _ => "holds an expression",
    }
}

/// Why native code does not run this `match`, for the program's author,
/// or `None` when [`supports_match`] takes it. It names the arm and what
/// in it is not run, so the author knows which line to change. `subject`
/// is the matched type as the program names it.
pub fn why_not_native(ty: &Type, subject: &str, arms: &[IrMatchArm]) -> Option<String> {
    if supports_match(ty, arms) {
        return None;
    }
    for arm in arms {
        let named = pattern_words(&arm.pattern);
        if let (true, IrPattern::Some_(inner)) = (crate::grounded_option(ty), &arm.pattern) {
            if !matches!(**inner, IrPattern::Wildcard | IrPattern::Bind { .. }) && !binds_nothing(inner) {
                return Some(format!("a `match` on `{subject}` whose `Some(...)` arm names a value inside another pattern, which native code does not take out of a grounded `Option` yet; bind the payload with `Some(name)` and match on it"));
            }
        }
        if !pattern_supported(&arm.pattern) {
            return Some(format!("a `match` on `{subject}` with an arm (`{named}`) whose pattern native code does not run yet"));
        }
        let held = arm.guard.as_ref().and_then(unsupported_words).map(|words| ("guard", words)).or_else(|| unsupported_words(&arm.body).map(|words| ("body", words)));
        if let (Some((_, words)), Some(side)) = (held, choice_side(ty, arms, &arm.pattern)) {
            return Some(format!("a choice between two values (`a if condition else b`, or a `match` on a `Bool`) where the value when it is {side} {words}, which native code does not run there yet"));
        }
        // A guard that passes a failure on runs natively in a `match` on a
        // name (`outage_lift::move_failing_guards_into_their_arms`); one
        // that reaches here is in a `match` on something else.
        if let (Some(("guard", _)), true) = (held, arm.guard.as_ref().is_some_and(crate::outage_lift::passes_failure_to_its_agent)) {
            return Some(format!("a `match` on `{subject}` whose `{named}` arm passes a failure on with `?` in its guard, which native code runs only in a `match` on a name; give the value a name first (`found = ...`) and match on `found`"));
        }
        if let Some((part, words)) = held {
            return Some(format!("a `match` on `{subject}` whose `{named}` arm {words} in its {part}, which native code does not run in a `match` arm yet"));
        }
    }
    Some(format!("a `match` on `{subject}` is not one native code runs yet"))
}

/// Which side of a choice between two values `pattern` is, `"true"` or
/// `"false"`, when `arms` are such a choice: a `match` on a `Bool` whose
/// arms are only `true`, `false` or `_`, with no guard. `a if condition
/// else b` is written as one, and the syntax tree's mark of which it was
/// does not reach here, so the words are true of both forms.
fn choice_side(ty: &Type, arms: &[IrMatchArm], pattern: &IrPattern) -> Option<&'static str> {
    let flag = |pattern: &IrPattern| match pattern {
        IrPattern::Literal(IrLiteral::Bool(holds)) => Some(Some(*holds)),
        IrPattern::Wildcard => Some(None),
        _ => None,
    };
    if *ty != Type::Bool || arms.iter().any(|arm| arm.guard.is_some() || flag(&arm.pattern).is_none()) {
        return None;
    }
    let side = match flag(pattern)? {
        Some(holds) => holds,
        // `_` is whichever side no earlier arm names.
        None => !arms.iter().find_map(|arm| flag(&arm.pattern).flatten())?,
    };
    Some(if side { "true" } else { "false" })
}

/// Why native code does not run this `match`, in the words both the check
/// and the code generator give: [`why_not_native`], or, when the arms are
/// ones native code runs, that the value matched on is one it does not lay
/// out. `subject` is the matched type as the program names it.
pub fn match_refusal(ty: &Type, subject: &str, arms: &[IrMatchArm]) -> String {
    why_not_native(ty, subject, arms).unwrap_or_else(|| format!("a `match` on `{subject}`, a value native code does not lay out yet"))
}

/// Why native code does not test `pattern` against a `subject` value, for
/// a pattern [`supports_match`] takes on its own but not on that type.
pub fn pattern_refusal(pattern: &IrPattern, subject: &str) -> String {
    format!("a `match` arm whose pattern (`{}`) native code does not test against a `{subject}` value yet", pattern_words(pattern))
}

/// Whether `p` binds `id`: the one rule, `IrPattern::binds`, which also
/// sees `At` and `Record` patterns.
pub(crate) fn pattern_binds(p: &IrPattern, id: corvid_resolve::LocalId) -> bool {
    p.binds(id)
}
