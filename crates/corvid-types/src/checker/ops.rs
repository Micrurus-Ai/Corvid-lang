//! Operator and try-form expression checks.
//!
//! Covers the subexpression shapes that aren't primary values or
//! calls: binary operators (arithmetic + comparison + logical),
//! unary operators (negation + boolean not), and the two `try`
//! forms (`expr?` propagation and `try expr on error retry …`).
//!
//! Extracted from `checker.rs` as part of Phase 20i responsibility
//! decomposition. All four methods extend the `Checker` impl in a
//! sibling submodule.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{BinaryOp, Expr, Span, UnaryOp};
use corvid_resolve::Binding;

impl<'a> Checker<'a> {
    /// Whether an operator with the grounded operand `grounded` and the
    /// operand `other`, which is not grounded, still gives a grounded
    /// result: only when `other` is the program's own text. Otherwise
    /// the sources end at `grounded`, recorded as the visible drop every
    /// other `Grounded<T> -> T` step is, so lowering unwraps it for both
    /// tiers and `@grounded_pure` refuses it.
    fn stays_grounded_beside(&mut self, grounded: &Expr, other: &Expr, other_ty: &Type, operator: Span) -> bool {
        // An operand that failed to check is reported for itself.
        if self.written_in_the_program(other) || matches!(other_ty.bare(), Type::Unknown) {
            return true;
        }
        self.grounded_coercion_sites.insert(grounded.span());
        self.unsourced_operands.insert(operator, other.span());
        false
    }

    /// The operator rule for a builtin method whose receiver or an
    /// argument is grounded: its result stays grounded only when every
    /// argument that goes into it ([`argument_goes_into_result`]) is
    /// grounded or written in the program. `doc.replace("limited", note)`
    /// with `note` unsourced was grounded by `doc` alone. Otherwise the
    /// sources end at each grounded input, recorded as the visible drop
    /// the operator's is, so lowering calls the method on the plain values
    /// on both tiers and `@grounded_pure` refuses it.
    ///
    /// [`argument_goes_into_result`]: crate::builtin_methods::argument_goes_into_result
    #[allow(clippy::too_many_arguments)]
    pub(super) fn method_result_stays_grounded(
        &mut self,
        receiver: &Expr,
        receiver_grounded: bool,
        args: &[Expr],
        arg_types: &[(Type, bool)],
        kind: crate::builtin_methods::BuiltinMethodKind,
        result: &Type,
        call: Span,
    ) -> bool {
        // The receiver is always part of the result, as an operand is:
        // `note.replace("NAME", doc)` is `note`'s text.
        let receiver_sourced = receiver_grounded || self.written_in_the_program(receiver);
        let unsourced = (!receiver_sourced).then(|| receiver.span()).or_else(|| {
            args.iter().zip(arg_types).enumerate().find_map(|(index, (arg, (ty, _)))| {
                let sourced = matches!(ty, Type::Grounded(_)) || matches!(ty.bare(), Type::Unknown) || self.written_in_the_program(arg);
                (!sourced && crate::builtin_methods::argument_goes_into_result(kind, result, index, ty)).then(|| arg.span())
            })
        });
        let Some(unsourced) = unsourced else { return true };
        if receiver_grounded {
            self.grounded_coercion_sites.insert(receiver.span());
        }
        for (arg, (ty, taken_grounded)) in args.iter().zip(arg_types) {
            if matches!(ty, Type::Grounded(_)) && !taken_grounded {
                self.grounded_coercion_sites.insert(arg.span());
            }
        }
        self.unsourced_operands.insert(call, unsourced);
        false
    }

    pub(super) fn check_binop(
        &mut self,
        op: BinaryOp,
        l: &Expr,
        r: &Expr,
        span: Span,
        expected: Option<&Type>,
    ) -> Type {
        // B06 — literal operands read as `Decimal` when one is expected.
        use BinaryOp::*;
        let lt = self.check_operand(l, expected);
        // The right side of `and` and `or` may not run, so a name only it
        // gives a value has none after (`value_before_read.rs`).
        let rt = match op {
            And => self.flow_may_not_run(super::value_before_read::Gap::RightSide("and"), |c| c.check_operand(r, expected)),
            Or => self.flow_may_not_run(super::value_before_read::Gap::RightSide("or"), |c| c.check_operand(r, expected)),
            _ => self.check_operand(r, expected),
        };

        // `&&` / `||` short-circuit; the Provenance Propagation design
        // (D1) scopes them out of the contagion law. Original logic,
        // operating on the un-stripped operand types.
        if matches!(op, And | Or) {
            // An `Uncertain<Bool>` decides as its `Bool` (confidence on
            // values CV-2); the confidence ends at the operator, which is
            // recorded as the conversion it is.
            self.record_condition(&lt, l.span());
            self.record_condition(&rt, r.span());
            let (lt, rt) = (lt.certain().clone(), rt.certain().clone());
            if !matches!(lt, Type::Bool | Type::Unknown) {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: "Bool".into(),
                        got: self.type_name(&lt),
                        context: "logical operator".into(),
                    },
                    l.span(),
                ));
            }
            if !matches!(rt, Type::Bool | Type::Unknown) {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: "Bool".into(),
                        got: self.type_name(&rt),
                        context: "logical operator".into(),
                    },
                    r.span(),
                ));
            }
            return Type::Bool;
        }
        self.operator_on(op, l, r, lt, rt, span)
    }

    /// What `op`, an operator that is not `and` or `or`, gives on `l` of
    /// type `lt` and `r` of type `rt`: grounded, uncertain or untrusted as
    /// its operands make it. A map's item is changed in place through this
    /// too, by the type the map holds and not the `Option` a read gives.
    pub(super) fn operator_on(&mut self, op: BinaryOp, l: &Expr, r: &Expr, lt: Type, rt: Type, span: Span) -> Type {
        use BinaryOp::*;
        // D1 part B — the contagion law. `Grounded<T>` is an applicative
        // functor: strip the `Grounded<>` wrapper(s) from the operands,
        // run the operator's normal type rule on the inner types, then
        // re-wrap the result if either operand was grounded.
        //
        // Dormant until slice 2b makes `data: grounded` produce
        // `Type::Grounded`. No program today carries an effect-grounded
        // type into an operator, and an explicit `Grounded<T>`
        // annotation flowing into an operator was a hard type error
        // before this slice — so for the current corpus this is purely
        // additive: it never changes an existing acceptance, only adds
        // new ones.
        // The result is grounded only when every operand is grounded or
        // written in the program (proposal "An operator's result is
        // grounded only when its operands are sourced"). One grounded
        // operand used to be enough, so model text with no source joined
        // to a retrieved document left as `Grounded<String>`.
        let contagious = match (matches!(lt.untainted(), Type::Grounded(_)), matches!(rt.untainted(), Type::Grounded(_))) {
            (true, true) => true,
            (true, false) => self.stays_grounded_beside(l, r, &rt, span),
            (false, true) => self.stays_grounded_beside(r, l, &lt, span),
            (false, false) => false,
        };
        // Confidence on values CV-2: an uncertain operand gives an
        // uncertain result, at the least confidence of what went in.
        let uncertain = lt.is_uncertain() || rt.is_uncertain();
        // Slice 50i — taint contagion: an operator with a tainted
        // operand yields a tainted result. `"prefix " + untrusted`
        // does not launder the untrusted content.
        let tainted = matches!(lt, Type::Tainted(_)) || matches!(rt, Type::Tainted(_));
        let lt = lt.bare().clone();
        let rt = rt.bare().clone();
        // Arithmetic on constants that can never succeed (calc Phase 3).
        self.check_constant_int_arithmetic(op, l, r, &lt, &rt, span);
        self.check_constant_float_arithmetic(op, l, r, &lt, &rt, span);

        // A side of a comparison written only as literals takes the other
        // side's type, as an annotated binding gives one its type:
        // `price == Some(10)` against an `Option<Decimal>`,
        // `zone == "Europe/Berlin"` against a `TimeZone`. It runs before
        // the type-specific rules below, so it applies to every type. Only
        // a comparison that would fail is re-read, so every accepted
        // comparison keeps its typing, and the re-read checks the literal
        // (an unknown zone is still an error).
        let (lt, rt) = if matches!(op, Eq | NotEq | Lt | LtEq | Gt | GtEq)
            && !lt.is_assignable_to(&rt)
            && !rt.is_assignable_to(&lt)
        {
            self.read_literal_side_by_the_other(l, r, lt, rt)
        } else {
            (lt, rt)
        };

        // `[] + items`: an empty list written beside a list takes that
        // list's type, as `xs: List<Int> = []` takes its annotation's.
        // Left untyped, the literal reached native code with no element
        // type and the build failed.
        let (lt, rt) = if matches!(op, Add) { self.read_empty_list_by_the_other(l, r, lt, rt) } else { (lt, rt) };

        // A `Secret` operand is checked first, so its message wins over
        // any other type's.
        let b06 = match self.check_secret_binop(op, l, r, &lt, &rt) {
            Some(secret) => Some(secret),
            None => match self.check_decimal_binop(op, l, r, &lt, &rt, span) {
                Some(decimal) => Some(decimal),
                None => match self.check_bytes_binop(op, l, r, &lt, &rt) {
                    Some(bytes) => Some(bytes),
                    None => self.check_time_binop(op, l, r, &lt, &rt),
                },
            },
        };
        let result = if let Some(b06) = b06 {
            b06
        } else {
            match op {
            // `+` is overloaded: numeric addition OR string concatenation.
            Add => match (&lt, &rt) {
                (Type::Int, Type::Int) => Type::Int,
                (Type::Float, Type::Float)
                | (Type::Int, Type::Float)
                | (Type::Float, Type::Int) => Type::Float,
                (Type::String, Type::String) => Type::String,
                (Type::List(a), Type::List(b)) if a.is_assignable_to(b) => Type::List(b.clone()),
                (Type::List(a), Type::List(b)) if b.is_assignable_to(a) => Type::List(a.clone()),
                (Type::Unknown, _) | (_, Type::Unknown) => Type::Unknown,
                (a, b) => {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: "Int, Float, two Strings, or two compatible Lists".into(),
                            got: format!("{} and {}", self.type_name(&a), self.type_name(&b)),
                            context: "`+` operator".into(),
                        },
                        l.span().merge(r.span()),
                    ));
                    Type::Unknown
                }
            },
            Sub | Mul | Div | Mod => match (&lt, &rt) {
                (Type::Int, Type::Int) => Type::Int,
                (Type::Float, Type::Float)
                | (Type::Int, Type::Float)
                | (Type::Float, Type::Int) => Type::Float,
                (Type::Unknown, _) | (_, Type::Unknown) => Type::Unknown,
                (a, b) => {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: "Int or Float".into(),
                            got: format!("{} and {}", self.type_name(&a), self.type_name(&b)),
                            context: "arithmetic operator".into(),
                        },
                        l.span().merge(r.span()),
                    ));
                    Type::Unknown
                }
            },
            Eq | NotEq | Lt | LtEq | Gt | GtEq => {
                if !lt.is_assignable_to(&rt) && !rt.is_assignable_to(&lt) {
                    self.errors.push(TypeError::new(
                        self.mismatch(&lt, &rt, "comparison".into()),
                        l.span().merge(r.span()),
                    ));
                }
                Type::Bool
            }
            And | Or => unreachable!("handled by the early return above"),
            }
        };

        // Re-wrap unless the operator itself failed (`Type::Unknown` is
        // the error/recovery sentinel — `Grounded<Unknown>` would add
        // no information and could mask the error downstream).
        let result = if contagious && !matches!(result, Type::Unknown) {
            Type::Grounded(Box::new(result))
        } else if uncertain {
            result.uncertain()
        } else {
            result
        };
        if tainted && !matches!(result, Type::Unknown) {
            Type::Tainted(Box::new(result))
        } else {
            result
        }
    }

    pub(super) fn check_unop(&mut self, op: UnaryOp, operand: &Expr, expected: Option<&Type>) -> Type {
        let t = match op {
            UnaryOp::Neg | UnaryOp::Pos => self.check_operand(operand, expected),
            UnaryOp::Not => self.check_expr(operand),
        };

        // D1 part B — the contagion law covers unary operators too:
        // strip `Grounded<>`, run the normal rule, re-wrap if the
        // operand was grounded. Dormant until slice 2b (see
        // `check_binop` for the full rationale).
        let contagious = matches!(t.untainted(), Type::Grounded(_));
        let uncertain = t.is_uncertain();
        let tainted = matches!(t, Type::Tainted(_));
        let t = t.bare().clone();

        let result = match op {
            UnaryOp::Neg | UnaryOp::Pos => match t {
                Type::Int => Type::Int,
                Type::Float => Type::Float,
                Type::Decimal => Type::Decimal,
                Type::Duration if op == UnaryOp::Neg => Type::Duration,
                Type::Unknown => Type::Unknown,
                other => {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: "Int, Float or Decimal".into(),
                            got: self.type_name(&other),
                            context: match op {
                                UnaryOp::Pos => "unary `+`".into(),
                                _ => "unary `-`".into(),
                            },
                        },
                        operand.span(),
                    ));
                    Type::Unknown
                }
            },
            UnaryOp::Not => match t {
                Type::Bool | Type::Unknown => Type::Bool,
                other => {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: "Bool".into(),
                            got: self.type_name(&other),
                            context: "unary `not`".into(),
                        },
                        operand.span(),
                    ));
                    Type::Bool
                }
            },
        };

        let result = if contagious && !matches!(result, Type::Unknown) {
            Type::Grounded(Box::new(result))
        } else if uncertain {
            result.uncertain()
        } else {
            result
        };
        if tainted && !matches!(result, Type::Unknown) {
            Type::Tainted(Box::new(result))
        } else {
            result
        }
    }

    pub(super) fn check_try_propagate(&mut self, inner: &Expr, span: Span) -> Type {
        let inner_ty = self.check_expr(inner);
        match inner_ty {
            Type::Result(ok, err) => {
                self.ensure_try_return_context(
                    &Type::Result(Box::new(Type::Unknown), err.clone()),
                    span,
                );
                (*ok).clone()
            }
            Type::Option(inner) => {
                self.ensure_try_return_context(&Type::Option(Box::new(Type::Unknown)), span);
                (*inner).clone()
            }
            Type::Unknown => Type::Unknown,
            other => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::InvalidTryPropagate {
                        got: self.type_name(&other),
                    },
                    span,
                ));
                Type::Unknown
            }
        }
    }

    pub(super) fn check_try_retry(
        &mut self,
        body: &Expr,
        has_timeout: bool,
        fallback: Option<&Expr>,
        failure: Option<&corvid_ast::Ident>,
        span: Span,
    ) -> Type {
        let before_body = self.flow_snapshot();
        let body_ty = self.check_expr(body);
        if let Some(fallback) = fallback {
            // `else failure -> ...`: the fallback reads the caught outage
            // as a `Failure`.
            if let Some(Binding::Local(local)) = failure.and_then(|name| self.bindings.get(&name.span)) {
                self.local_types.insert(*local, Type::Failure);
            }
            // The body may fail part way and the fallback run in its place:
            // a name goes on with a value when both give it one.
            let body_end = self.flow_snapshot();
            self.flow_restore(before_body);
            let ty = self.check_try_else(body, body_ty, fallback, span);
            let fallback_end = self.flow_snapshot();
            use super::value_before_read::Gap;
            self.flow_join(vec![(body_end, Gap::TryBody), (fallback_end, Gap::TryElse)]);
            return ty;
        }
        match body_ty {
            Type::Result(_, _) | Type::Option(_) | Type::Stream(_) | Type::Unknown => body_ty,
            // A `timeout` clause legitimizes ANY body type (slice
            // 50k): any call can hang, and expiry surfaces as a
            // runtime error (retryable when a retry clause is also
            // present). The Result/Option requirement only ever
            // existed for value-level retry semantics.
            other if has_timeout => other,
            other => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::InvalidRetryTarget {
                        got: self.type_name(&other),
                    },
                    span,
                ));
                Type::Unknown
            }
        }
    }

    /// `try <body> ... else <fallback>`: the form has the body's type, of
    /// any kind, since the fallback answers an outage, not a value; the
    /// fallback must be assignable to it. A connector operation that
    /// declares `on failure` already returns its outages as a value, so
    /// wrapping its call in `else` is refused with what to match instead.
    fn check_try_else(&mut self, body: &Expr, body_ty: Type, fallback: &Expr, span: Span) -> Type {
        let fallback_ty = self.check_expr(fallback);
        if let Some((operation, variant)) = self.operation_with_on_failure(body) {
            self.errors.push(TypeError::new(
                TypeErrorKind::TryElseAroundOnFailure { operation, variant },
                span,
            ));
            return body_ty;
        }
        if body_ty != Type::Unknown && fallback_ty != Type::Unknown && !fallback_ty.is_assignable_to(&body_ty) {
            self.errors.push(TypeError::new(
                TypeErrorKind::TryElseFallbackType {
                    expected: self.type_name(&body_ty),
                    got: self.type_name(&fallback_ty),
                },
                fallback.span(),
            ));
        }
        body_ty
    }

    /// The connector operation `body` calls directly, with the variant
    /// its `on failure` names, when it declares one.
    fn operation_with_on_failure(&self, body: &Expr) -> Option<(String, String)> {
        let Expr::Call { callee, .. } = body else { return None };
        let Expr::Ident { name, .. } = callee.as_ref() else { return None };
        self.file.decls.iter().find_map(|decl| match decl {
            corvid_ast::Decl::Connector(connector) => connector.operations.iter().find_map(|op| {
                let variant = op.on_failure.as_ref()?;
                (op.name.name == name.name).then(|| (op.name.name.clone(), variant.name.clone()))
            }),
            _ => None,
        })
    }

    fn ensure_try_return_context(&mut self, required: &Type, span: Span) {
        match &self.current_return {
            Some(current) if required.is_assignable_to(current) => {}
            Some(current) => self.errors.push(TypeError::new(
                TypeErrorKind::TryPropagateReturnMismatch {
                    expected: self.type_name(&required),
                    got: self.type_name(&current),
                },
                span,
            )),
            None => self.errors.push(TypeError::new(
                TypeErrorKind::TryPropagateReturnMismatch {
                    expected: self.type_name(&required),
                    got: "no enclosing return type".into(),
                },
                span,
            )),
        }
    }

    /// In a comparison whose sides do not match, re-check the side that
    /// is written only as literals against the other side's type, and
    /// return both types. When neither or both sides are literals, the
    /// types are returned unchanged.
    fn read_literal_side_by_the_other(&mut self, l: &Expr, r: &Expr, lt: Type, rt: Type) -> (Type, Type) {
        let (left_literal, right_literal) = (self.is_literal_expr(l), self.is_literal_expr(r));
        if right_literal && !left_literal && !matches!(lt, Type::Unknown) {
            let rt = self.check_expr_as(r, Some(&lt)).bare().clone();
            (lt, rt)
        } else if left_literal && !right_literal && !matches!(rt, Type::Unknown) {
            let lt = self.check_expr_as(l, Some(&rt)).bare().clone();
            (lt, rt)
        } else {
            (lt, rt)
        }
    }

    /// `[]` beside a list of a known element type is read as that type.
    fn read_empty_list_by_the_other(&mut self, l: &Expr, r: &Expr, lt: Type, rt: Type) -> (Type, Type) {
        let empty = |e: &Expr| matches!(e, Expr::List { items, .. } if items.is_empty());
        let typed = |ty: &Type| matches!(ty, Type::List(item) if !matches!(**item, Type::Unknown));
        if empty(l) && !empty(r) && typed(&rt) {
            (self.check_expr_as(l, Some(&rt)).bare().clone(), rt)
        } else if empty(r) && !empty(l) && typed(&lt) {
            let rt = self.check_expr_as(r, Some(&lt)).bare().clone();
            (lt, rt)
        } else {
            (lt, rt)
        }
    }

    /// Whether `e` is written only as literals: a text, number or bool
    /// literal, `None`, `Some`, `Ok` or `Err` of one, or a list of them.
    /// The constructors are recognised by what they resolve to, so a
    /// declared variant that happens to be called `Some` is not one.
    pub(super) fn is_literal_expr(&self, e: &Expr) -> bool {
        use corvid_resolve::{Binding, BuiltIn};
        match e {
            Expr::Literal { value, .. } => !matches!(value, corvid_ast::Literal::Nothing),
            _ if super::decimal::is_number_literal_expr(e) => true,
            Expr::Ident { name, .. } => {
                matches!(self.bindings.get(&name.span), Some(Binding::BuiltIn(BuiltIn::None)))
            }
            Expr::Call { callee, args, .. } => match callee.as_ref() {
                Expr::Ident { name, .. } => {
                    matches!(
                        self.bindings.get(&name.span),
                        Some(Binding::BuiltIn(BuiltIn::Some | BuiltIn::Ok | BuiltIn::Err))
                    ) && args.len() == 1
                        && self.is_literal_expr(&args[0])
                }
                _ => false,
            },
            Expr::List { items, .. } => !items.is_empty() && items.iter().all(|item| self.is_literal_expr(item)),
            _ => false,
        }
    }
}
