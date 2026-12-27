//! `match` expression typing + exhaustiveness (slice 45i).
//!
//! Pattern typing walks each arm's pattern against the scrutinee's
//! type, binding pattern variables into the checker's local-type
//! table. Exhaustiveness is decided per scrutinee kind:
//!
//! - **Sum types**: every variant must be irrefutably covered (a
//!   `Variant(...)` pattern whose subpatterns are all irrefutable,
//!   with no guard) or a catch-all arm must exist.
//! - **Option**: `Some(<irrefutable>)` + `None` (or catch-all).
//! - **Result**: `Ok(<irrefutable>)` + `Err(<irrefutable>)`.
//! - **Bool**: `true` + `false` literals.
//! - **Everything else** (Int, String, structs, …) requires a
//!   catch-all arm — literals can never enumerate these types.
//!
//! A guard makes an arm refutable: guarded arms never count toward
//! exhaustiveness.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Expr, MatchArm, Pattern, Span};
use corvid_resolve::Binding;
use std::collections::BTreeSet;

impl<'a> Checker<'a> {
    pub(super) fn check_match(
        &mut self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        span: Span,
        expected: Option<&Type>,
        from_if_else: bool,
    ) -> Type {
        let scrut_ty = self.check_expr(scrutinee);
        // Tainted methods TM-3: a `match` on an untrusted value takes it
        // apart as its plain type. Every name a pattern binds out of it is
        // untrusted, and which arm runs is what the value says, so the
        // arms are chosen by untrusted data: a call that needs approval
        // is refused in them, as in an `if` on an untrusted `Bool`.
        let untrusted = matches!(scrut_ty, Type::Tainted(_));
        let scrut_ty = scrut_ty.untainted().clone();
        let outer_branch = self.untrusted_branch;
        if untrusted {
            self.untrusted_branch = Some(scrutinee.span());
        }
        let outer_pattern = std::mem::replace(&mut self.pattern_untrusted, untrusted);

        let mut result_ty: Option<Type> = None;
        let mut arm_types: Vec<(Span, Type)> = Vec::with_capacity(arms.len());
        // Every arm starts from what held a value before the `match`, and
        // a name goes on after it with a value only when every arm gave it
        // one (`value_before_read.rs`).
        self.flow_enter_match(from_if_else);
        // The names with a value when the `match` begins.
        let held_before: std::collections::HashSet<corvid_resolve::LocalId> = self.local_types.keys().copied().collect();
        self.enter_match();
        for (index, arm) in arms.iter().enumerate() {
            self.flow_enter_arm();
            // An arm may not run: a name from before the `match` keeps its
            // type, and a name new to the arms is each arm's own (`branch_bindings.rs`).
            let no_value = self.names_an_arm_may_find_empty(&arms[..index], arm, &scrut_ty, &held_before);
            self.enter_arm(arm.guard.is_some(), no_value);
            self.check_pattern(&arm.pattern, &scrut_ty);
            self.flow_after_pattern();
            self.leave_arm_pattern();
            if let Some(guard) = &arm.guard {
                let g_ty = self.check_expr(guard);
                // A guard on an untrusted part chooses the arm too.
                let g_ty = match g_ty {
                    Type::Tainted(inner) => {
                        if self.untrusted_branch.is_none() {
                            self.untrusted_branch = Some(guard.span());
                        }
                        *inner
                    }
                    other => other,
                };
                self.record_condition(&g_ty, guard.span());
                let g_ty = g_ty.certain().clone();
                if !matches!(g_ty, Type::Bool | Type::Unknown) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: "Bool".into(),
                            got: self.type_name(&g_ty),
                            context: "match arm guard".into(),
                        },
                        guard.span(),
                    ));
                }
            }
            let body_ty = self.check_expr_as(&arm.body, expected.or(result_ty.as_ref()));
            self.leave_arm();
            self.flow_leave_arm();
            arm_types.push((arm.body.span(), body_ty.clone()));
            result_ty = Some(match result_ty {
                None => body_ty,
                Some(prev) => {
                    // An arm that is untrusted where another is plain
                    // gives an untrusted result: the taint is never
                    // dropped by choosing an arm.
                    // An arm that is uncertain where another is plain
                    // gives an uncertain result, whichever comes first.
                    let (prev, body_ty) = match prev.join(&body_ty) {
                        Some(joined) if joined.is_uncertain() && prev.is_uncertain() != body_ty.is_uncertain() => {
                            (joined.clone(), joined)
                        }
                        _ => (prev, body_ty),
                    };
                    let (plain_prev, plain_body) = (prev.untainted(), body_ty.untainted());
                    if matches!(prev, Type::Tainted(_)) != matches!(body_ty, Type::Tainted(_))
                        && (plain_body.is_assignable_to(plain_prev) || plain_prev.is_assignable_to(plain_body))
                    {
                        let wider = if plain_body.is_assignable_to(plain_prev) { plain_prev } else { plain_body };
                        Type::Tainted(Box::new(wider.clone()))
                    } else if body_ty.is_assignable_to(&prev) {
                        prev
                    } else if prev.is_assignable_to(&body_ty) {
                        // Int -> Float style widening across arms.
                        body_ty
                    } else if let Some(joined) = prev.join(&body_ty) {
                        // Conflicts with different cases join into one
                        // that holds both.
                        joined
                    } else {
                        self.errors.push(TypeError::new(
                            if from_if_else {
                                TypeErrorKind::ConditionalSides {
                                    then_type: self.type_name(&prev),
                                    else_type: self.type_name(&body_ty),
                                }
                            } else {
                                self.mismatch(&prev, &body_ty, "match arm result".into())
                            },
                            arm.body.span(),
                        ));
                        prev
                    }
                }
            });
        }

        self.leave_match();
        self.flow_leave_match();
        self.pattern_untrusted = outer_pattern;
        self.note_amount_patterns(scrutinee, arms);
        // An arm that propagates a failure with `?` leaves the agent, so
        // what follows the `match` runs only because of what the value
        // said; otherwise the influence ends with the arms.
        let leaves = arms.iter().any(|arm| {
            let mut propagates = false;
            corvid_ast::visit::walk_expr(&arm.body, &mut |expr| propagates |= matches!(expr, Expr::TryPropagate { .. }));
            propagates
        });
        if !leaves {
            self.untrusted_branch = outer_branch;
        }

        self.check_exhaustiveness(&scrut_ty, arms, span);
        let result_ty = result_ty.unwrap_or(Type::Unknown);
        // An arm that is grounded where another is plain gives a plain
        // result: that arm's sources are dropped there, so it is recorded
        // as the coercion it is. Unrecorded, `@grounded_pure` would not see
        // a `match` launder a grounded value.
        for (arm_span, arm_ty) in arm_types {
            self.record_if_grounded_coercion(&arm_ty, &result_ty, arm_span);
        }
        result_ty
    }

    /// Type one pattern against the scrutinee type, binding pattern
    /// variables.
    pub(super) fn check_pattern(&mut self, pattern: &Pattern, scrut_ty: &Type) {
        self.check_pattern_in(pattern, scrut_ty, false)
    }

    /// [`Self::check_pattern`], where `grounded` says the value is a part
    /// of a grounded value. A pattern that takes a `Grounded<T>` apart
    /// looks through the wrapper, and every name it binds is grounded by
    /// the same sources (grounded methods GM-3), as a field read is. A
    /// pattern that binds the whole value binds it as it is.
    fn check_pattern_in(&mut self, pattern: &Pattern, scrut_ty: &Type, grounded: bool) {
        let binds_whole = match pattern {
            Pattern::Wildcard { .. } | Pattern::At { .. } => true,
            Pattern::Name { name, .. } => matches!(self.bindings.get(&name.span), Some(Binding::Local(_))),
            _ => false,
        };
        if let Type::Grounded(inner) = scrut_ty {
            if !binds_whole {
                return self.check_pattern_in(pattern, inner, true);
            }
        }
        // Confidence on values CV-2: a pattern takes an `Uncertain<T>`
        // apart as its `T`, and every name it binds is as uncertain.
        if let Type::Uncertain(inner) = scrut_ty {
            if !binds_whole {
                let outer = std::mem::replace(&mut self.pattern_uncertain, true);
                self.check_pattern_in(pattern, inner, grounded);
                self.pattern_uncertain = outer;
                return;
            }
        }
        let untrusted = self.pattern_untrusted;
        let uncertain = self.pattern_uncertain;
        let bound = |ty: &Type| {
            let ty = if grounded { crate::builtin_methods::grounded_method_result(ty.clone()) } else { ty.clone() };
            let ty = if uncertain { ty.uncertain() } else { ty };
            if untrusted { crate::builtin_methods::tainted_method_result(ty) } else { ty }
        };
        match pattern {
            Pattern::Wildcard { .. } => {}
            // A number literal matched against a `Decimal` is one, as a
            // number literal assigned to a `Decimal` is (B06): read from
            // its digits, exact, and recorded so lowering reads it the
            // same way. It was once typed `Float` and refused.
            Pattern::Literal { value: value @ (corvid_ast::Literal::Int(_) | corvid_ast::Literal::Float { .. }), span }
                if matches!(scrut_ty, Type::Decimal) =>
            {
                let ty = self.check_decimal_literal(value, *span);
                self.types.insert(*span, ty);
            }
            Pattern::Literal { value, span } => {
                // A duration literal is held to the rules it has in an
                // expression: a calendar unit, or a value with no exact
                // duration, is the same error here.
                if let corvid_ast::Literal::Duration { count, unit } = value {
                    if let Err(message) = crate::duration_literal_value(count, unit) {
                        self.errors.push(TypeError::new(TypeErrorKind::DurationLiteralInvalid { message }, *span));
                    }
                }
                let lit_ty = literal_type(value);
                if !lit_ty.is_assignable_to(scrut_ty) && !scrut_ty.is_assignable_to(&lit_ty) {
                    self.errors.push(TypeError::new(
                        self.mismatch(&scrut_ty, &lit_ty, "literal pattern".into()),
                        *span,
                    ));
                }
            }
            // `lib.Red`: a variant of a sum type the module declares.
            Pattern::Name { name, module: Some(alias), .. } => {
                if let Some(found) = self.module_variant_pattern(alias, name) {
                    self.check_variant_owner_is(&found.owner, &name.name, scrut_ty, name.span);
                }
            }
            // `lib.Shade(n)`: its fields are read in the module.
            Pattern::Variant { name, module: Some(alias), args, span } => {
                let field_tys: Vec<Type> = match self.module_variant_pattern(alias, name) {
                    Some(found) => {
                        self.check_variant_owner_is(&found.owner, &name.name, scrut_ty, name.span);
                        let field_tys: Vec<Type> =
                            found.variant.fields.iter().map(|field| self.field_type_in(&field.ty, found.module)).collect();
                        if args.len() != field_tys.len() {
                            self.errors.push(TypeError::new(
                                TypeErrorKind::ArityMismatch { callee: name.name.clone(), expected: field_tys.len(), got: args.len() },
                                *span,
                            ));
                        }
                        field_tys
                    }
                    None => Vec::new(),
                };
                // A field with no known type still binds its names.
                for (index, arg) in args.iter().enumerate() {
                    self.check_pattern_in(arg, field_tys.get(index).unwrap_or(&Type::Unknown), grounded);
                }
            }
            Pattern::Name { name, .. } => {
                match self.bindings.get(&name.span) {
                    // Unit-variant pattern: verify it belongs to the
                    // scrutinee's sum type.
                    Some(Binding::Decl(def_id)) => {
                        self.check_variant_pattern_owner(*def_id, scrut_ty, name.span);
                    }
                    // `Deleted` pattern over a conflict.
                    Some(Binding::BuiltIn(corvid_resolve::BuiltIn::Deleted)) => {
                        self.check_conflict_case(crate::types::ConflictCase::Deleted, scrut_ty, name.span);
                    }
                    // `Timeout` and the other failure kinds, over a
                    // `FailureKind`.
                    Some(Binding::BuiltIn(corvid_resolve::BuiltIn::FailureCase(kind))) => {
                        if !matches!(scrut_ty, Type::FailureKind | Type::Unknown) {
                            self.errors.push(TypeError::new(
                                TypeErrorKind::TypeMismatch {
                                    expected: self.type_name(&scrut_ty),
                                    got: format!("the failure kind `{}`", kind.name()),
                                    context: "pattern".into(),
                                },
                                name.span,
                            ));
                        }
                    }
                    // `None` pattern over Option.
                    Some(Binding::BuiltIn(_)) => {
                        if !matches!(scrut_ty, Type::Option(_) | Type::Unknown) {
                            self.errors.push(TypeError::new(
                                TypeErrorKind::TypeMismatch {
                                    expected: self.type_name(&scrut_ty),
                                    got: "None".into(),
                                    context: "pattern".into(),
                                },
                                name.span,
                            ));
                        }
                    }
                    // Binding: the name takes the scrutinee's type.
                    Some(Binding::Local(local_id)) => {
                        self.bind_local(*local_id, &name.name, bound(scrut_ty), name.span);
                    }
                    _ => {}
                }
            }
            Pattern::At { name, inner, .. } => {
                if let Some(Binding::Local(local_id)) = self.bindings.get(&name.span) {
                    self.bind_local(*local_id, &name.name, bound(scrut_ty), name.span);
                }
                self.check_pattern_in(inner, scrut_ty, grounded);
            }
            Pattern::Variant { name, args, span, .. } => {
                match self.bindings.get(&name.span).cloned() {
                    Some(Binding::Decl(def_id)) => {
                        self.check_variant_pattern_owner(def_id, scrut_ty, name.span);
                        // Subpatterns against the variant's declared
                        // field types.
                        // Read in the module that declares the variant.
                        let field_tys: Vec<Type> = match self.variant_of(def_id) {
                            Some(found) => {
                                found.variant.fields.iter().map(|field| self.field_type_in(&field.ty, found.module)).collect()
                            }
                            None => Vec::new(),
                        };
                        if args.len() != field_tys.len() {
                            self.errors.push(TypeError::new(
                                TypeErrorKind::ArityMismatch {
                                    callee: name.name.clone(),
                                    expected: field_tys.len(),
                                    got: args.len(),
                                },
                                *span,
                            ));
                        }
                        for (arg, fty) in args.iter().zip(field_tys.iter()) {
                            self.check_pattern_in(arg, fty, grounded);
                        }
                    }
                    Some(Binding::BuiltIn(b)) => {
                        use corvid_resolve::BuiltIn;
                        let inner_ty = match (b, scrut_ty) {
                            (BuiltIn::Some, Type::Option(inner)) => (**inner).clone(),
                            (BuiltIn::Ok, Type::Result(ok, _)) => (**ok).clone(),
                            (BuiltIn::Err, Type::Result(_, err)) => (**err).clone(),
                            (BuiltIn::Changed | BuiltIn::Taken, Type::Conflict(row, _)) => {
                                let case = if b == BuiltIn::Changed {
                                    crate::types::ConflictCase::Changed
                                } else {
                                    crate::types::ConflictCase::Taken
                                };
                                self.check_conflict_case(case, scrut_ty, name.span);
                                (**row).clone()
                            }
                            (_, Type::Unknown) => Type::Unknown,
                            _ => {
                                self.errors.push(TypeError::new(
                                    TypeErrorKind::TypeMismatch {
                                        expected: self.type_name(&scrut_ty),
                                        got: format!("a `{}` pattern", name.name),
                                        context: "pattern".into(),
                                    },
                                    *span,
                                ));
                                Type::Unknown
                            }
                        };
                        if args.len() != 1 {
                            self.errors.push(TypeError::new(
                                TypeErrorKind::ArityMismatch {
                                    callee: name.name.clone(),
                                    expected: 1,
                                    got: args.len(),
                                },
                                *span,
                            ));
                        }
                        for arg in args {
                            self.check_pattern_in(arg, &inner_ty, grounded);
                        }
                    }
                    _ => {}
                }
            }
            Pattern::Record {
                name,
                fields,
                rest,
                span,
            } => {
                // The named type must BE the scrutinee's record type.
                let owner = match scrut_ty {
                    Type::Struct(id) => Some(*id),
                    _ => None,
                };
                let named = match self.bindings.get(&name.span) {
                    Some(Binding::Decl(id)) => Some(*id),
                    _ => None,
                };
                if let (Some(o), Some(n)) = (owner, named) {
                    if o != n {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::TypeMismatch {
                                expected: self.type_name(&scrut_ty),
                                got: name.name.clone(),
                                context: "record pattern".into(),
                            },
                            *span,
                        ));
                    }
                }
                let Some(ty_decl) = named.and_then(|n| self.types_by_id.get(&n).copied()) else {
                    return;
                };
                let mut seen: BTreeSet<String> = BTreeSet::new();
                for fp in fields {
                    seen.insert(fp.name.name.clone());
                    let Some(field) = ty_decl
                        .fields
                        .iter()
                        .find(|f| f.name.name == fp.name.name)
                    else {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::UnknownField {
                                struct_name: name.name.clone(),
                                field: fp.name.name.clone(),
                                nearest: None,
                            },
                            fp.span,
                        ));
                        continue;
                    };
                    let fty = self.type_ref_to_type(&field.ty);
                    // The field as it is read here, grounded or uncertain
                    // as a name bound to it is: lowering reads it to give
                    // each destructured name its path of typed field reads.
                    self.types.insert(fp.span, bound(&fty));
                    match &fp.pattern {
                        Some(sub) => self.check_pattern_in(sub, &fty, grounded),
                        None => {
                            // Shorthand binds the field name.
                            if let Some(Binding::Local(local_id)) =
                                self.bindings.get(&fp.name.span)
                            {
                                self.bind_local(*local_id, &fp.name.name, bound(&fty), fp.name.span);
                            }
                        }
                    }
                }
                if !rest && seen.len() != ty_decl.fields.len() {
                    let missing: Vec<String> = ty_decl
                        .fields
                        .iter()
                        .filter(|f| !seen.contains(&f.name.name))
                        .map(|f| f.name.name.clone())
                        .collect();
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: format!(
                                "all fields of `{}` (missing: {}) or a `..` rest marker",
                                name.name,
                                missing.join(", ")
                            ),
                            got: format!("{} field pattern(s)", fields.len()),
                            context: "record pattern".into(),
                        },
                        *span,
                    ));
                }
            }
        }
    }

    /// A conflict case pattern must be one the matched value can be:
    /// `Changed` against an `insert`'s conflict is an error, because the
    /// arm could never run.
    fn check_conflict_case(&mut self, case: crate::types::ConflictCase, scrut_ty: &Type, span: Span) {
        match scrut_ty {
            Type::Conflict(_, cases) if cases.contains(case) => {}
            Type::Conflict(_, cases) => {
                let possible: Vec<String> = cases.cases().map(|c| format!("`{}`", c.name())).collect();
                self.errors.push(TypeError::new(
                    TypeErrorKind::ImpossibleConflictCase { case: case.name().into(), possible: possible.join(" or ") },
                    span,
                ));
            }
            Type::Unknown => {}
            other => self.errors.push(TypeError::new(
                TypeErrorKind::TypeMismatch {
                    expected: self.type_name(&other),
                    got: format!("the conflict case `{}`", case.name()),
                    context: "pattern".into(),
                },
                span,
            )),
        }
    }

    fn check_variant_pattern_owner(&mut self, variant_id: corvid_resolve::DefId, scrut_ty: &Type, span: Span) {
        let Some(owner) = self.variant_of(variant_id).map(|found| found.owner) else {
            return;
        };
        let variant = self.symbols.get(variant_id).name.clone();
        self.check_variant_owner_is(&owner, &variant, scrut_ty, span);
    }

    /// A variant pattern must belong to the scrutinee's sum type.
    fn check_variant_owner_is(&mut self, owner: &Type, variant: &str, scrut_ty: &Type, span: Span) {
        match scrut_ty {
            scrutinee if scrutinee == owner => {}
            Type::Unknown => {}
            other => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: self.type_name(&other),
                        got: variant.to_string(),
                        context: "variant pattern".into(),
                    },
                    span,
                ));
            }
        }
    }

    /// Decide exhaustiveness for the scrutinee type; report a single
    /// error naming what's missing.
    fn check_exhaustiveness(&mut self, scrut_ty: &Type, arms: &[MatchArm], span: Span) {
        // A `match` takes a grounded value apart by what is inside it.
        let scrut_ty = match scrut_ty {
            Type::Grounded(inner) | Type::Uncertain(inner) => &**inner,
            other => other,
        };
        // A catch-all arm (no guard, irrefutable pattern) covers
        // every scrutinee type.
        if arms
            .iter()
            .any(|a| a.guard.is_none() && self.pattern_is_irrefutable(&a.pattern))
        {
            return;
        }
        // Covered at any depth: `Err(Some(x))` and `Err(None)` cover
        // `Err(_)`. The per-type reasons below then only name what is
        // missing.
        let rows: Vec<Vec<&Pattern>> = arms.iter().filter(|a| a.guard.is_none()).map(|a| vec![&a.pattern]).collect();
        if self.rows_cover(&rows, std::slice::from_ref(scrut_ty)) {
            return;
        }
        // What is missing is named as an arm would write it: `Some(Other)`,
        // not `Some(_)`, when only that case of the payload is left out. A
        // type with unboundedly many values has no such name, and falls to
        // the reasons below.
        let unmatched = self.unmatched_patterns(&rows, scrut_ty);
        if !unmatched.is_empty() && unmatched.iter().all(|pattern| pattern != "_") {
            let named: Vec<String> = unmatched.iter().map(|pattern| format!("`{pattern}`")).collect();
            let missing = match named.as_slice() {
                [one] => one.clone(),
                [first, second] => format!("{first} and {second}"),
                [most @ .., last] => format!("{} and {last}", most.join(", ")),
                [] => unreachable!("checked non-empty above"),
            };
            self.errors.push(TypeError::new(TypeErrorKind::NonExhaustiveMatch { missing }, span));
            return;
        }
        let missing: Option<String> = match scrut_ty {
            Type::Struct(_) | Type::ImportedStruct(_) => {
                let Some((ty_decl, _)) = self.type_decl_of(scrut_ty) else {
                    return;
                };
                if ty_decl.variants.is_empty() {
                    // Record scrutinee without catch-all.
                    Some("a catch-all arm (`_ -> ...` or a binding)".into())
                } else {
                    let covered: BTreeSet<String> = arms
                        .iter()
                        .filter(|a| a.guard.is_none())
                        .filter_map(|a| self.irrefutably_covered_variant(&a.pattern))
                        .collect();
                    let missing_variants: Vec<String> = ty_decl
                        .variants
                        .iter()
                        .map(|v| v.name.name.clone())
                        .filter(|v| !covered.contains(v))
                        .collect();
                    if missing_variants.is_empty() {
                        None
                    } else {
                        Some(format!("variant(s) `{}`", missing_variants.join("`, `")))
                    }
                }
            }
            Type::Option(_) => {
                let mut has_some = false;
                let mut has_none = false;
                for arm in arms.iter().filter(|a| a.guard.is_none()) {
                    match &arm.pattern {
                        Pattern::Variant { name, args, .. }
                            if name.name == "Some"
                                && args.iter().all(|p| self.pattern_is_irrefutable(p)) =>
                        {
                            has_some = true
                        }
                        Pattern::Name { name, .. } if name.name == "None" => has_none = true,
                        _ => {}
                    }
                }
                match (has_some, has_none) {
                    (true, true) => None,
                    (false, true) => Some("`Some(_)`".into()),
                    (true, false) => Some("`None`".into()),
                    (false, false) => Some("`Some(_)` and `None`".into()),
                }
            }
            Type::Result(_, _) => {
                let mut has_ok = false;
                let mut has_err = false;
                for arm in arms.iter().filter(|a| a.guard.is_none()) {
                    if let Pattern::Variant { name, args, .. } = &arm.pattern {
                        if args.iter().all(|p| self.pattern_is_irrefutable(p)) {
                            match name.name.as_str() {
                                "Ok" => has_ok = true,
                                "Err" => has_err = true,
                                _ => {}
                            }
                        }
                    }
                }
                match (has_ok, has_err) {
                    (true, true) => None,
                    (false, true) => Some("`Ok(_)`".into()),
                    (true, false) => Some("`Err(_)`".into()),
                    (false, false) => Some("`Ok(_)` and `Err(_)`".into()),
                }
            }
            Type::Bool => {
                let mut has_true = false;
                let mut has_false = false;
                for arm in arms.iter().filter(|a| a.guard.is_none()) {
                    if let Pattern::Literal {
                        value: corvid_ast::Literal::Bool(b),
                        ..
                    } = &arm.pattern
                    {
                        if *b {
                            has_true = true
                        } else {
                            has_false = true
                        }
                    }
                }
                match (has_true, has_false) {
                    (true, true) => None,
                    _ => Some("both `true` and `false`".into()),
                }
            }
            Type::Unknown => None,
            _ => Some("a catch-all arm (`_ -> ...` or a binding)".into()),
        };
        if let Some(missing) = missing {
            self.errors.push(TypeError::new(
                TypeErrorKind::NonExhaustiveMatch { missing },
                span,
            ));
        }
    }

    /// Does this pattern match EVERY value of its type?
    pub(super) fn pattern_is_irrefutable(&self, pattern: &Pattern) -> bool {
        match pattern {
            Pattern::Wildcard { .. } => true,
            Pattern::Name { name, .. } => {
                // A bare name is irrefutable only if it's a BINDING —
                // a unit-variant pattern is refutable.
                matches!(self.bindings.get(&name.span), Some(Binding::Local(_)))
            }
            Pattern::At { inner, .. } => self.pattern_is_irrefutable(inner),
            Pattern::Literal { .. } | Pattern::Variant { .. } => false,
            Pattern::Record { fields, .. } => fields.iter().all(|fp| match &fp.pattern {
                Some(sub) => self.pattern_is_irrefutable(sub),
                None => true,
            }),
        }
    }

    /// If this no-guard pattern irrefutably covers exactly one sum
    /// variant, return its name.
    fn irrefutably_covered_variant(&self, pattern: &Pattern) -> Option<String> {
        match pattern {
            // `lib.Red`, once the checker found it in the module.
            Pattern::Name { name, module: Some(_), .. } => self.imported_calls.contains_key(&name.span).then(|| name.name.clone()),
            Pattern::Name { name, .. } => {
                if let Some(Binding::Decl(id)) = self.bindings.get(&name.span) {
                    if self.is_variant(*id) {
                        return Some(name.name.clone());
                    }
                }
                None
            }
            Pattern::Variant { name, args, .. } => {
                if args.iter().all(|p| self.pattern_is_irrefutable(p)) {
                    Some(name.name.clone())
                } else {
                    None
                }
            }
            Pattern::At { inner, .. } => self.irrefutably_covered_variant(inner),
            _ => None,
        }
    }
}

fn literal_type(lit: &corvid_ast::Literal) -> Type {
    match lit {
        corvid_ast::Literal::Int(_) => Type::Int,
        corvid_ast::Literal::Float { value: _, .. } => Type::Float,
        corvid_ast::Literal::String(_) => Type::String,
        corvid_ast::Literal::Bool(_) => Type::Bool,
        corvid_ast::Literal::Nothing => Type::Nothing,
        corvid_ast::Literal::Duration { .. } => Type::Duration,
    }
}
