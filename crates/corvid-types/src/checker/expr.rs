//! Expression dispatch, identifier/decl lookup, and field access.
//!
//! `check_expr_as` is the main expression dispatch — it walks
//! every `Expr` variant and routes to the right sub-checker
//! (ops for binary/unary/try; call for call nodes; primitive
//! checks for literal/ident/field/list/index). `type_of_ident`
//! and `type_of_decl` resolve names to types. `check_field`
//! validates struct field access.
//!
//! Extracted from `checker.rs` as part of Phase 20i responsibility
//! decomposition.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind, TypeWarning, TypeWarningKind};
use crate::types::Type;
use corvid_ast::{Expr, Ident, Literal, ReplayArm, ReplayPattern, Span, ToolArgPattern};
use corvid_resolve::{Binding, BuiltIn, DeclKind, DefId, ReplayPatternBinding};
use std::path::Path;

impl<'a> Checker<'a> {
    pub(super) fn check_expr(&mut self, e: &Expr) -> Type {
        self.check_expr_as(e, None)
    }

    pub(super) fn check_expr_as(&mut self, e: &Expr, expected: Option<&Type>) -> Type {
        let ty = match e {
            // B06 — a number literal where a `Decimal` is meant is one.
            Expr::Literal { value: value @ (Literal::Int(_) | Literal::Float { .. }), span }
                if matches!(expected, Some(Type::Decimal)) =>
            {
                self.check_decimal_literal(value, *span)
            }
            // An integer literal where a `Float` is meant is one, when a
            // `Float` holds it exactly (`ratio: Float = 1`).
            Expr::Literal { value: Literal::Int(n), span } if matches!(expected, Some(Type::Float)) => {
                if !int_is_exact_float(*n) {
                    self.errors.push(TypeError::new(TypeErrorKind::FloatLiteralInexact { literal: *n }, *span));
                }
                Type::Float
            }
            // A whole number beyond `Int`'s range, which the lexer keeps as
            // its digits. A `Decimal` slot reads it exactly (the arm
            // above); a `Float` slot takes it when a `Float` holds it
            // exactly; anywhere else it is refused, never rounded.
            Expr::Literal { value: Literal::Float { value, text }, span }
                if text.bytes().all(|digit| digit.is_ascii_digit()) && !matches!(expected, Some(Type::Decimal)) =>
            {
                if matches!(expected, Some(Type::Float)) && format!("{value:.0}") == *text {
                    Type::Float
                } else {
                    self.errors.push(TypeError::new(TypeErrorKind::IntLiteralOutOfRange { literal: text.clone() }, *span));
                    Type::Int
                }
            }
            // B06 — likewise for a `Currency` and a `Locale`.
            Expr::Literal { value: Literal::String(code), span } if matches!(expected, Some(Type::Currency)) => {
                self.check_currency_literal(code, *span)
            }
            Expr::Literal { value: Literal::String(tag), span } if matches!(expected, Some(Type::Locale)) => {
                self.check_locale_literal(tag, *span)
            }
            // B06 — a string literal where a `TimeZone` is meant is one.
            Expr::Literal { value: Literal::String(name), span } if matches!(expected, Some(Type::TimeZone)) => {
                self.check_time_zone_literal(name, *span)
            }
            Expr::Literal { value: Literal::Duration { count, unit }, span } => {
                if let Err(message) = crate::duration_literal_value(count, unit) {
                    self.errors.push(TypeError::new(TypeErrorKind::DurationLiteralInvalid { message }, *span));
                }
                Type::Duration
            }
            Expr::Literal { value, .. } => match value {
                Literal::Duration { .. } => Type::Duration,
                Literal::Int(_) => Type::Int,
                Literal::Float { value: _, .. } => Type::Float,
                Literal::String(_) => Type::String,
                Literal::Bool(_) => Type::Bool,
                Literal::Nothing => Type::Nothing,
            },
            Expr::Ident { name, .. } => {
                let ty = self.type_of_ident(name);
                // A lambda that uses a function value with effects, to
                // hand it to an agent or a built-in method or to return
                // it, does what that value does: handed on, it may be
                // called by whoever receives the lambda.
                self.calls_value_with_effects |= ty.holds_function_with_effects();
                // A bare `None` or `Deleted` takes its payload type from
                // where it goes.
                match (&ty, expected, self.bindings.get(&name.span)) {
                    (Type::Option(inner), Some(expected @ Type::Option(_)), Some(Binding::BuiltIn(BuiltIn::None)))
                        if **inner == Type::Unknown => expected.clone(),
                    (Type::Conflict(..), Some(Type::Conflict(row, _)), Some(Binding::BuiltIn(BuiltIn::Deleted))) => {
                        Type::Conflict(row.clone(), crate::types::ConflictCases::ALL)
                    }
                    _ => ty,
                }
            }
            Expr::Call { callee, args, span } => {
                let outer = std::mem::replace(&mut self.call_being_checked, *span);
                let result = self.check_call(callee, args, *span, expected);
                self.call_being_checked = outer;
                e.browser_state_initializer().and_then(|initial| self.types.get(&initial.span()))
                    .filter(|ty| matches!(ty, Type::List(_))).cloned().unwrap_or(result)
            }
            Expr::FieldAccess {
                target,
                field,
                span,
            } => self.check_field(target, field, *span),
            Expr::Index {
                target,
                index,
                span,
            } => {
                let wrapped_ty = self.check_expr(target);
                // An index reads into a grounded or an untrusted list or
                // map as into the value inside it, and what it reads
                // carries the sources or the mark, as a field read's and
                // a loop's item do.
                //
                // The index or key chooses what is read, so a grounded or
                // an untrusted one marks the read too, as an operand marks
                // an operator's result.
                let mut untrusted = matches!(wrapped_ty, Type::Tainted(_));
                let mut grounded = matches!(wrapped_ty.untainted(), Type::Grounded(_));
                let mut uncertain = wrapped_ty.is_uncertain();
                let target_ty = wrapped_ty.bare().clone();
                // Map read (45g): m[k] types the key against K and
                // returns Option<V> — absence is a value, not a trap.
                let read_ty = if let Type::Map(key_ty, val_ty) = &target_ty {
                    let kt = self.check_expr_as(index, Some(key_ty));
                    untrusted |= matches!(kt, Type::Tainted(_));
                    grounded |= matches!(kt.untainted(), Type::Grounded(_));
                    uncertain |= kt.is_uncertain();
                    let kt = kt.bare().clone();
                    if !kt.is_assignable_to(key_ty) {
                        self.errors.push(TypeError::new(
                            self.mismatch(&key_ty, &kt, "map key".into()),
                            index.span(),
                        ));
                    }
                    Type::Option(val_ty.clone())
                } else {
                    let index_ty = self.check_expr(index);
                    untrusted |= matches!(index_ty, Type::Tainted(_));
                    grounded |= matches!(index_ty.untainted(), Type::Grounded(_));
                    uncertain |= index_ty.is_uncertain();
                    let index_ty = index_ty.bare().clone();
                    // Index must be Int.
                    if !matches!(index_ty, Type::Int | Type::Unknown) {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::TypeMismatch {
                                expected: "Int".into(),
                                got: self.type_name(&index_ty),
                                context: "list index".into(),
                            },
                            index.span(),
                        ));
                    }
                    match target_ty {
                        Type::List(elem) => (*elem).clone(),
                        Type::Unknown => Type::Unknown,
                        other => {
                            self.errors.push(TypeError::new(
                                TypeErrorKind::TypeMismatch {
                                    expected: "List".into(),
                                    got: self.type_name(&other),
                                    context: "indexed value".into(),
                                },
                                *span,
                            ));
                            Type::Unknown
                        }
                    }
                };
                match read_ty {
                    Type::Unknown => Type::Unknown,
                    read => {
                        let read = if grounded { crate::builtin_methods::grounded_method_result(read) } else { read };
                        let read = if uncertain { read.uncertain() } else { read };
                        if untrusted && !matches!(read, Type::Tainted(_)) { Type::Tainted(Box::new(read)) } else { read }
                    }
                }
            }
            Expr::BinOp {
                op,
                left,
                right,
                span,
            } => self.check_binop(*op, left, right, *span, expected),
            Expr::UnOp { op, operand, .. } => self.check_unop(*op, operand, expected),
            Expr::Match {
                scrutinee,
                arms,
                from_if_else,
                span,
            } => self.check_match(scrutinee, arms, *span, expected, *from_if_else),
            Expr::Lambda { params, body, deprecated_fn, span } => {
                // `fn (x) -> ...` is the spelling before `x -> ...`:
                // still accepted, and said.
                if let Some(keyword) = deprecated_fn {
                    self.warnings.push(crate::errors::TypeWarning::new(crate::errors::TypeWarningKind::LambdaKeywordDeprecated, *keyword));
                }
                // Its body runs later or never (`value_before_read.rs`).
                use super::value_before_read::Gap;
                self.flow_may_not_run(Gap::MayNotRun("the lambda's body"), |c| c.check_lambda(params, body, *span, expected))
            }
            Expr::ParallelFor { var, iterable, limit, body, .. } => {
                use super::value_before_read::Gap;
                self.flow_may_not_run(Gap::MayNotRun("the `parallel for` body"), |c| {
                    c.check_parallel_for(var, iterable, limit, body, expected)
                })
            }
            Expr::StructLiteral {
                name,
                fields,
                spread,
                rest,
                span,
            } => self.check_struct_literal(name, fields, spread.as_deref(), *rest, *span),
            Expr::MapLiteral { entries, span } => {
                let (mut key_ty, mut val_ty) = match (entries.is_empty(), expected) {
                    (true, Some(Type::Map(key, value))) => ((**key).clone(), (**value).clone()),
                    _ => (Type::Unknown, Type::Unknown),
                };
                for (i, (k, v)) in entries.iter().enumerate() {
                    // A key takes the expected key type, as a value takes
                    // the expected value type: `{1.0: "one"}` where a
                    // `Map<Decimal, String>` is meant has `Decimal` keys,
                    // and `{"EUR": 30 seconds}` a `Currency` key.
                    let expected_key = match expected {
                        Some(Type::Map(key, _)) => Some(key.as_ref()),
                        _ if i > 0 => Some(&key_ty),
                        _ => None,
                    };
                    let kt = self.check_expr_as(k, expected_key);
                    let expected_value = match expected {
                        Some(Type::Map(_, value)) => Some(value.as_ref()),
                        _ if i > 0 => Some(&val_ty),
                        _ => None,
                    };
                    let vt = self.check_expr_as(v, expected_value);
                    if i == 0 {
                        key_ty = kt;
                        val_ty = vt;
                        continue;
                    }
                    if !kt.is_assignable_to(&key_ty)
                        && !matches!(key_ty, Type::Unknown)
                        && !matches!(kt, Type::Unknown)
                    {
                        self.errors.push(TypeError::new(
                            self.mismatch(&key_ty, &kt, format!("map key {}", i + 1)),
                            k.span(),
                        ));
                    }
                    if !vt.is_assignable_to(&val_ty)
                        && !matches!(val_ty, Type::Unknown)
                        && !matches!(vt, Type::Unknown)
                    {
                        if matches!(val_ty, Type::Int) && matches!(vt, Type::Float) {
                            val_ty = Type::Float;
                        } else if !(matches!(val_ty, Type::Float) && matches!(vt, Type::Int)) {
                            self.errors.push(TypeError::new(
                                self.mismatch(&val_ty, &vt, format!("map value {}", i + 1)),
                                v.span(),
                            ));
                        }
                    }
                }
                let _ = span;
                Type::Map(Box::new(key_ty), Box::new(val_ty))
            }
            Expr::List { items, span } => {
                // Infer element type from the first item; every other
                // item must be assignable to it.
                let mut elem_ty = match (items.is_empty(), expected) {
                    (true, Some(Type::List(elem))) => elem.as_ref().clone(),
                    _ => Type::Unknown,
                };
                for (i, item) in items.iter().enumerate() {
                    let expected_item = match expected {
                        Some(Type::List(element)) => Some(element.as_ref()),
                        _ if i > 0 => Some(&elem_ty),
                        _ => None,
                    };
                    let item_ty = self.check_expr_as(item, expected_item);
                    if i == 0 {
                        elem_ty = item_ty;
                    } else if !item_ty.is_assignable_to(&elem_ty)
                        && !matches!(elem_ty, Type::Unknown)
                        && !matches!(item_ty, Type::Unknown)
                    {
                        // Allow Int → Float promotion (matching binop rule).
                        if !(matches!(elem_ty, Type::Int) && matches!(item_ty, Type::Float)
                            || matches!(elem_ty, Type::Float) && matches!(item_ty, Type::Int))
                        {
                            self.errors.push(TypeError::new(
                                self.mismatch(&elem_ty, &item_ty, format!("list element {}", i + 1)),
                                item.span(),
                            ));
                        } else if matches!(elem_ty, Type::Int) && matches!(item_ty, Type::Float) {
                            // Promote list to Float.
                            elem_ty = Type::Float;
                        }
                    } else {
                        // D5: a Grounded<T> item flowing into a list
                        // inferred as List<T> by the first element is a
                        // silent grounded-to-bare coercion site.
                        self.record_if_grounded_coercion(&item_ty, &elem_ty, item.span());
                    }
                }
                let _ = span;
                Type::List(Box::new(elem_ty))
            }
            Expr::TryPropagate { inner, span } => self.check_try_propagate(inner, *span),
            Expr::TrustBoundary { inner, .. } => {
                let inner_ty = self.check_expr(inner);
                match inner_ty {
                    Type::Tainted(unwrapped) => *unwrapped,
                    // trusted() on an untainted value is harmless —
                    // the identity — so refactors that remove a
                    // taint source upstream don't break call sites.
                    other => other,
                }
            }
            Expr::TryRetry {
                body,
                timeout_ms,
                fallback,
                failure,
                span,
                ..
            } => self.check_try_retry(body, timeout_ms.is_some(), fallback.as_deref(), failure.as_ref(), *span),
            Expr::Replay {
                trace,
                arms,
                else_body,
                ..
            } => {
                use super::value_before_read::Gap;
                self.flow_may_not_run(Gap::MayNotRun("one arm of the `replay`"), |c| c.check_replay_expr(trace, arms, else_body))
            }
        };
        self.types.insert(e.span(), ty.clone());
        ty
    }

    pub(super) fn type_of_ident(&mut self, id: &Ident) -> Type {
        let Some(binding) = self.bindings.get(&id.span) else {
            // Could be the resolver-skipped callee of an approve label —
            // the approve path handles that; in other contexts we give up
            // gracefully to avoid cascading errors.
            return Type::Unknown;
        };
        match binding {
            Binding::Local(lid) => self.read_local(*lid, &id.name, id.span),
            Binding::Decl(def_id) => self.type_of_decl(*def_id, id),
            Binding::BuiltIn(b) => match b {
                BuiltIn::Int
                | BuiltIn::Float
                | BuiltIn::Decimal
                | BuiltIn::Duration
                | BuiltIn::Instant
                | BuiltIn::TimeZone
                | BuiltIn::ZonedTime
                | BuiltIn::Currency
                | BuiltIn::Locale
                | BuiltIn::Bytes
                | BuiltIn::Tensor
                | BuiltIn::Secret
                | BuiltIn::String
                | BuiltIn::Bool
                | BuiltIn::Nothing
                | BuiltIn::List
                | BuiltIn::Map
                | BuiltIn::Stream
                | BuiltIn::Result
                | BuiltIn::Option
                | BuiltIn::Weak
                | BuiltIn::Partial
                | BuiltIn::ResumeToken
                | BuiltIn::Grounded
                // Phase 33S3a — naming `DbHandle` in value
                // position (e.g. `let x = DbHandle`) is a TypeAsValue
                // error, just like the other primitive type names.
                // A `DbHandle` value can only come from `db_open`.
                | BuiltIn::DbHandle
                // Phase 33R5b-a — same shape for the JSON
                // primitives: a `JsonValue` can only come from
                // `json_parse`, and a `JsonBuilder` can only come
                // from `json_object_new`.
                | BuiltIn::JsonValue
                | BuiltIn::JsonBuilder
                // Slice 51f — `Upload` / `Page` are HTTP-boundary type
                // names; naming one in value position is a TypeAsValue
                // error like the other type constructors.
                | BuiltIn::Upload
                | BuiltIn::Page
                // B05 — a `Response` comes only from a connector call.
                | BuiltIn::Response
                | BuiltIn::Conflict
                // An `Embedding` comes only from a model's `embed`.
                | BuiltIn::Embedding
                // A `Ranked` comes only from a search or a reranker.
                | BuiltIn::Ranked
                // An `Uncertain` comes only from a prompt's answer.
                | BuiltIn::Uncertain
                // B03 — a `RegexMatch` comes only from the regex methods.
                | BuiltIn::RegexMatch
                // A `Segment` comes only from a speech model's `transcribe`.
                | BuiltIn::Segment
                // A `TextChunk` comes only from `text.chunks(size)`.
                | BuiltIn::TextChunk
                // A `Refused` comes only from asking a field's rule.
                | BuiltIn::Refused
                // B01 — a `JsonError` comes only from `from_json`.
                | BuiltIn::JsonError
                // A `Failure` comes only from a caught outage.
                | BuiltIn::Failure
                | BuiltIn::FailureKind
                // A failure kind is a pattern; no program builds one.
                | BuiltIn::FailureCase(_)
                // B10 — a `Caller` comes only from a verified session.
                | BuiltIn::Caller => {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeAsValue {
                            name: id.name.clone(),
                        },
                        id.span,
                    ));
                    Type::Unknown
                }
                BuiltIn::Ok
                | BuiltIn::Err
                | BuiltIn::Some
                | BuiltIn::WeakNew
                | BuiltIn::WeakUpgrade
                | BuiltIn::StreamMerge
                | BuiltIn::Resume
                | BuiltIn::StreamResumeToken
                | BuiltIn::Ask
                | BuiltIn::LiveArguments
                | BuiltIn::LiveField
                | BuiltIn::BrowserRowKey
                | BuiltIn::BrowserFieldKey
                | BuiltIn::BrowserFields
                | BuiltIn::FormFor
                | BuiltIn::ButtonFor
                | BuiltIn::AddressFor
                | BuiltIn::Range
                | BuiltIn::Changed
                | BuiltIn::Taken
                | BuiltIn::Choose => {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::BareFunctionReference {
                            name: id.name.clone(),
                        },
                        id.span,
                    ));
                    Type::Unknown
                }
                BuiltIn::None => Type::Option(Box::new(Type::Unknown)),
                BuiltIn::Deleted => Type::Conflict(Box::new(Type::Unknown), crate::types::ConflictCases::ALL),
            },
        }
    }

    /// Produce the value-position type of a top-level declaration.
    pub(super) fn type_of_decl(&mut self, id: DefId, ident: &Ident) -> Type {
        let entry = self.symbols.get(id);
        match entry.kind {
            DeclKind::Variant => {
                // Bare unit variant (`Pending`) is a value of the
                // owning sum type; a payload variant must be called.
                let Some(found) = self.variant_of(id) else {
                    return Type::Unknown;
                };
                if !found.variant.fields.is_empty() {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::NotCallable {
                            got: format!(
                                "bare reference to variant `{}` — it carries {} field(s); construct it with `{}(...)`",
                                ident.name,
                                found.variant.fields.len(),
                                ident.name
                            ),
                        },
                        ident.span,
                    ));
                }
                found.owner
            }
            DeclKind::Fn => {
                let function = self.fns_by_id[&id];
                Type::Function {
                    params: function.params.iter().map(|p| self.type_ref_to_type(&p.ty)).collect(),
                    ret: Box::new(self.type_ref_to_type(&function.return_ty)),
                    effect: corvid_ast::Effect::Safe,
                    has_effects: false,
                }
            }
            DeclKind::Tool
            | DeclKind::Prompt
            | DeclKind::Agent
            | DeclKind::Fixture => {
                // Referencing without a call is currently an error.
                // (Callers that need the function signature look it up by id.)
                self.errors.push(TypeError::new(
                    TypeErrorKind::BareFunctionReference {
                        name: ident.name.clone(),
                    },
                    ident.span,
                ));
                Type::Unknown
            }
            DeclKind::Type => {
                let is_table = crate::table_decl(self.file, entry.span).is_some();
                let name = ident.name.clone();
                self.errors.push(TypeError::new(
                    if is_table { TypeErrorKind::TableAsValue { name } } else { TypeErrorKind::TypeAsValue { name } },
                    ident.span,
                ));
                Type::Unknown
            }
            DeclKind::ImportedUse => {
                if let Some(modules) = self.module_resolution {
                    if let Some(target) = modules.lookup_imported_use(&ident.name) {
                        if let Some(module) = modules.lookup_by_path(&target.module_path) {
                            if let Some(function) = self.imported_fn_value(module, target.export.def_id, ident.span) {
                                return function;
                            }
                            // An imported type's name is no more a value
                            // than a type of this file is.
                            if matches!(target.export.kind, DeclKind::Type) {
                                self.errors.push(TypeError::new(TypeErrorKind::TypeAsValue { name: ident.name.clone() }, ident.span));
                            }
                        }
                    }
                }
                Type::Unknown
            }
            DeclKind::Import
            | DeclKind::Store
            | DeclKind::Eval
            | DeclKind::Test
            | DeclKind::Mock
            | DeclKind::Effect
            | DeclKind::Model
            | DeclKind::Server
            | DeclKind::Identity
            | DeclKind::Database => Type::Unknown,
        }
    }

    pub(super) fn check_field(&mut self, target: &Expr, field: &Ident, span: Span) -> Type {
        if let (Expr::Ident { name, .. }, Some(modules)) = (target, self.module_resolution) {
            if matches!(self.bindings.get(&name.span), Some(Binding::Decl(id)) if self.symbols.get(*id).kind == DeclKind::Import) {
                // `lib.Red`: a variant of a public sum type of the module.
                if let Some((found, target)) = self.variant_in_module(&name.name, &field.name) {
                    self.imported_calls.insert(span, target);
                    if !found.variant.fields.is_empty() {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::NotCallable {
                                got: format!(
                                    "bare reference to variant `{}.{}` — it carries {} field(s); construct it with `{}.{}(...)`",
                                    name.name, field.name, found.variant.fields.len(), name.name, field.name,
                                ),
                            },
                            span,
                        ));
                    }
                    return found.owner;
                }
                match modules.lookup_member(&name.name, &field.name) {
                    corvid_resolve::ModuleLookup::Found { module, export } => {
                        if let Some(ty) = self.imported_fn_value(module, export.def_id, span) {
                            return ty;
                        }
                    }
                    corvid_resolve::ModuleLookup::Private => {
                        self.errors.push(TypeError::new(TypeErrorKind::ImportedDeclIsPrivate {
                            alias: name.name.clone(), name: self.private_member_name(&name.name, &field.name),
                        }, span));
                        return Type::Unknown;
                    }
                    corvid_resolve::ModuleLookup::UnknownMember => {
                        self.errors.push(TypeError::new(TypeErrorKind::UnknownImportMember {
                            alias: name.name.clone(), name: field.name.clone(),
                        }, span));
                        return Type::Unknown;
                    }
                    corvid_resolve::ModuleLookup::UnknownAlias => {}
                }
            }
        }
        if let Some(ty) = self.refuse_variant_through_its_type(target, field, span) {
            return ty;
        }
        let target_ty = self.check_expr(target);
        self.field_type(&target_ty, target, field, span)
    }

    /// The type of `field` read from a value of `target_ty`.
    fn field_type(&mut self, target_ty: &Type, target: &Expr, field: &Ident, span: Span) -> Type {
        match target_ty {
            // Grounded reads GR-1: a field of a grounded record is grounded
            // by the record's sources, so provenance flows into the parts of
            // a value as it flows through lists, and nothing is laundered.
            Type::Grounded(inner) => match self.field_type(inner, target, field, span) {
                Type::Unknown => Type::Unknown,
                grounded @ Type::Grounded(_) => grounded,
                // A grounded value's confidence is in its grounding.
                Type::Uncertain(field_ty) => Type::Grounded(field_ty),
                field_ty => Type::Grounded(Box::new(field_ty)),
            },
            // Confidence on values CV-2: a field of an uncertain record
            // is as uncertain as the record.
            Type::Uncertain(inner) => self.field_type(inner, target, field, span).uncertain(),
            // A field of an untrusted record is untrusted: the taint flows
            // into the parts of a value as it flows through an operator, a
            // method or a loop, and reading a field never drops it.
            Type::Tainted(inner) => crate::builtin_methods::tainted_method_result(self.field_type(inner, target, field, span)),
            Type::Struct(def_id) => {
                let type_decl = *self
                    .types_by_id
                    .get(def_id)
                    .expect("struct DefId not indexed");
                if let Some(f) = type_decl.fields.iter().find(|f| f.name.name == field.name) {
                    self.type_ref_to_type(&f.ty)
                } else {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::UnknownField {
                            struct_name: type_decl.name.name.clone(),
                            field: field.name.clone(),
                            nearest: crate::errors::nearest_name(&field.name, type_decl.fields.iter().map(|f| f.name.name.as_str())),
                        },
                        span,
                    ));
                    Type::Unknown
                }
            }
            Type::ImportedStruct(imported) => {
                let Some(module) = self
                    .module_resolution
                    .and_then(|modules| modules.lookup_by_path(Path::new(&imported.module_path)))
                else {
                    return Type::Unknown;
                };
                let Some((struct_name, fields)) = imported_type_fields(module, imported.def_id)
                else {
                    return Type::Unknown;
                };
                if let Some(f) = fields.iter().find(|f| f.name.name == field.name) {
                    self.imported_type_ref_to_type(&f.ty, module)
                } else {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::UnknownField {
                            struct_name: struct_name.to_string(),
                            field: field.name.clone(),
                            nearest: None,
                        },
                        span,
                    ));
                    Type::Unknown
                }
            }
            Type::Partial(inner) => self.check_partial_field(inner, field, span),
            Type::JsonError | Type::RegexMatch | Type::Segment | Type::TextChunk | Type::Failure | Type::Refused => {
                let fields: Vec<(&str, Type)> = match target_ty {
                    Type::JsonError => crate::builtin_methods::json_error_fields().into(),
                    Type::Failure => crate::builtin_methods::failure_fields().into(),
                    Type::Segment => crate::builtin_methods::segment_fields().into(),
                    Type::TextChunk => crate::builtin_methods::text_chunk_fields().into(),
                    Type::Refused => crate::builtin_methods::refused_fields().into(),
                    _ => crate::builtin_methods::regex_match_fields().into(),
                };
                match fields.into_iter().find(|(name, _)| *name == field.name) {
                    Some((_, ty)) => ty,
                    None => {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::UnknownField {
                                struct_name: self.type_name(&target_ty),
                                field: field.name.clone(),
                                nearest: None,
                            },
                            span,
                        ));
                        Type::Unknown
                    }
                }
            }
            Type::Ranked(item) => match Type::ranked_fields(item).into_iter().find(|(name, _)| *name == field.name) {
                Some((_, ty)) => ty,
                None => {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::UnknownField { struct_name: self.type_name(&target_ty), field: field.name.clone(), nearest: None },
                        span,
                    ));
                    Type::Unknown
                }
            },
            Type::ModelOutputs(outputs) => match outputs.fields.iter().find(|(name, _)| name == &field.name) {
                Some((_, ty)) => ty.clone(),
                None => {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::UnknownField { struct_name: outputs.type_name(), field: field.name.clone(), nearest: None },
                        span,
                    ));
                    Type::Unknown
                }
            },
            Type::RouteParams(fields) => {
                if let Some((_, ty)) = fields.iter().find(|(name, _)| name == &field.name) {
                    ty.clone()
                } else {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::UnknownField {
                            struct_name: crate::errors::ROUTE_ADDRESS.into(),
                            field: field.name.clone(),
                            nearest: None,
                        },
                        span,
                    ));
                    Type::Unknown
                }
            }
            Type::Unknown => Type::Unknown,
            other => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::NotAStruct {
                        got: self.type_name(&other),
                    },
                    target.span(),
                ));
                Type::Unknown
            }
        }
    }

    fn check_partial_field(&mut self, inner: &Type, field: &Ident, span: Span) -> Type {
        match inner {
            Type::Struct(def_id) => {
                let type_decl = *self
                    .types_by_id
                    .get(def_id)
                    .expect("struct DefId not indexed");
                if let Some(f) = type_decl.fields.iter().find(|f| f.name.name == field.name) {
                    Type::Option(Box::new(self.type_ref_to_type(&f.ty)))
                } else {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::UnknownField {
                            struct_name: type_decl.name.name.clone(),
                            field: field.name.clone(),
                            nearest: None,
                        },
                        span,
                    ));
                    Type::Unknown
                }
            }
            Type::ImportedStruct(imported) => {
                let Some(module) = self
                    .module_resolution
                    .and_then(|modules| modules.lookup_by_path(Path::new(&imported.module_path)))
                else {
                    return Type::Unknown;
                };
                let Some((struct_name, fields)) = imported_type_fields(module, imported.def_id)
                else {
                    return Type::Unknown;
                };
                if let Some(f) = fields.iter().find(|f| f.name.name == field.name) {
                    Type::Option(Box::new(self.imported_type_ref_to_type(&f.ty, module)))
                } else {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::UnknownField {
                            struct_name: struct_name.to_string(),
                            field: field.name.clone(),
                            nearest: None,
                        },
                        span,
                    ));
                    Type::Unknown
                }
            }
            Type::Unknown => Type::Unknown,
            other => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::NotAStruct {
                        got: format!("Partial<{}>", self.type_name(&other)),
                    },
                    span,
                ));
                Type::Unknown
            }
        }
    }

    /// Typecheck a `replay <trace>: when <pat> ... else <body>`
    /// expression (Phase 21 slice 21-inv-E-3).
    ///
    /// - `<trace>` must be `TraceId`, `String` (coerces), or `Unknown`.
    /// - Each arm's capture (whole-event `as <ident>` and per-arg
    ///   `tool(name, <ident>)`) gets its type from the resolver's
    ///   `replay_pattern_bindings` side-table: LLM captures take the
    ///   prompt's return type; tool-arg captures take the tool's
    ///   first-arg type; approve captures are `Bool`.
    /// - The replay expression's result type is the join of every
    ///   arm body and the `else` body. Arms whose bodies can't be
    ///   unified with the first arm emit `ReplayArmTypeMismatch`.
    /// - Duplicate `when` patterns warn `ReplayUnreachableArm`.
    pub(super) fn check_replay_expr(
        &mut self,
        trace: &Expr,
        arms: &[ReplayArm],
        else_body: &Expr,
    ) -> Type {
        let trace_ty = self.check_expr(trace);
        match &trace_ty {
            Type::TraceId | Type::String | Type::Unknown => {}
            other => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::ReplayTraceNotATraceId {
                        got: self.type_name(&other),
                    },
                    trace.span(),
                ));
            }
        }

        // Track earlier arms by normalized pattern fingerprint for
        // unreachable-arm diagnostics.
        let mut seen_patterns: Vec<(String, Span)> = Vec::new();

        let mut joined: Option<Type> = None;

        for arm in arms {
            let fingerprint = replay_pattern_fingerprint(&arm.pattern);
            if let Some((_, first_span)) = seen_patterns
                .iter()
                .find(|(fp, _)| fp == &fingerprint)
                .cloned()
            {
                self.warnings.push(TypeWarning::new(
                    TypeWarningKind::ReplayUnreachableArm {
                        pattern: fingerprint.clone(),
                        first_arm_span: first_span,
                    },
                    arm.span,
                ));
            } else {
                seen_patterns.push((fingerprint, arm.span));
            }

            self.register_replay_arm_capture_types(arm);

            let arm_ty = self.check_expr(&arm.body);
            // D5: replay arm bodies that strip a `Grounded<T>` to fit
            // the running joined type are silent coercion sites; record
            // them so IR lowering can insert a visible discard.
            if let Some(existing) = joined.as_ref() {
                let from = arm_ty.clone();
                self.record_if_grounded_coercion(&from, existing, arm.body.span());
            }
            unify_replay_arm_type(&mut joined, arm_ty, &mut self.errors, &self.types_by_id, arm, "a `when` arm");
        }

        let else_ty = self.check_expr(else_body);
        // D5: same for the `else` arm.
        if let Some(existing) = joined.as_ref() {
            let from = else_ty.clone();
            self.record_if_grounded_coercion(&from, existing, else_body.span());
        }
        unify_replay_arm_type_for_else(&mut joined, else_ty, &mut self.errors, &self.types_by_id, else_body);

        joined.unwrap_or(Type::Unknown)
    }

    /// Register types for the locals a replay arm's captures
    /// introduce. `whole-event as <ident>` binds a local whose type
    /// mirrors the recorded event's payload; `tool(..., <ident>)`
    /// binds a local of the tool's first-arg type.
    fn register_replay_arm_capture_types(&mut self, arm: &ReplayArm) {
        // Whole-event capture type: varies by pattern kind.
        if let Some(capture) = &arm.capture {
            let ty = self.replay_whole_event_capture_type(&arm.pattern);
            if let Some(Binding::Local(local_id)) = self.bindings.get(&capture.span).cloned() {
                self.local_types.insert(local_id, ty);
            }
        }

        // Tool-arg capture type: first-arg type of the resolved tool.
        if let ReplayPattern::Tool {
            arg: ToolArgPattern::Capture { span, .. },
            span: pattern_span,
            ..
        } = &arm.pattern
        {
            let ty = self.replay_tool_arg_capture_type(*pattern_span);
            if let Some(Binding::Local(local_id)) = self.bindings.get(span).cloned() {
                self.local_types.insert(local_id, ty);
            }
        }
    }

    /// Compute the whole-event `as <ident>` capture's type for one
    /// of the three pattern kinds. Falls back to `Unknown` when the
    /// resolver couldn't bind the pattern (e.g. on an unknown prompt
    /// name — the error is already in `self.errors`, so downstream
    /// code degrades to Unknown gracefully).
    fn replay_whole_event_capture_type(&self, pattern: &ReplayPattern) -> Type {
        match pattern {
            ReplayPattern::Llm { span, .. } => match self.replay_pattern_bindings.get(span) {
                Some(ReplayPatternBinding::Llm(def_id)) => self.prompt_return_type(*def_id),
                _ => Type::Unknown,
            },
            ReplayPattern::Tool { span, .. } => match self.replay_pattern_bindings.get(span) {
                Some(ReplayPatternBinding::Tool(def_id)) => self.tool_return_type(*def_id),
                _ => Type::Unknown,
            },
            ReplayPattern::Approve { .. } => Type::Bool,
        }
    }

    /// Compute the per-arg capture type for a `tool("name", <ident>)`
    /// pattern: the tool's first parameter type. `pattern_span` is
    /// used to look up the resolved tool DefId.
    fn replay_tool_arg_capture_type(&self, pattern_span: Span) -> Type {
        let Some(ReplayPatternBinding::Tool(def_id)) =
            self.replay_pattern_bindings.get(&pattern_span).copied()
        else {
            return Type::Unknown;
        };
        self.tool_first_param_type(def_id)
    }

    /// Look up the return type of a prompt by its DefId. The prompt
    /// decl stores a `TypeRef` (surface form); resolve it with
    /// `type_ref_to_type`. Requires `&mut self` for that helper, so
    /// this path is factored as a take-&mut method.
    fn prompt_return_type(&self, def_id: DefId) -> Type {
        let Some(prompt) = self.prompts_by_id.get(&def_id) else {
            return Type::Unknown;
        };
        type_ref_to_type_readonly(&prompt.return_ty, self)
    }

    fn tool_return_type(&self, def_id: DefId) -> Type {
        let Some(tool) = self.tools_by_id.get(&def_id) else {
            return Type::Unknown;
        };
        type_ref_to_type_readonly(&tool.return_ty, self)
    }

    fn tool_first_param_type(&self, def_id: DefId) -> Type {
        let Some(tool) = self.tools_by_id.get(&def_id) else {
            return Type::Unknown;
        };
        let Some(first) = tool.params.first() else {
            return Type::Unknown;
        };
        type_ref_to_type_readonly(&first.ty, self)
    }
}

// Free helpers outside the impl block.
//
// `type_ref_to_type` (the method-side version) mutates `self.errors`
// on malformed generic arity, which would cascade noise if we called
// it from deep inside replay checking — errors about the replay
// arm should point at the arm, not at a prompt's internal TypeRef.
// This read-only mirror accepts the same input shape but doesn't
// record diagnostics; malformed types degrade to `Type::Unknown`
// (the prompt/tool decl's own typecheck has already emitted any
// diagnostics).
pub(super) fn type_ref_to_type_readonly(tr: &corvid_ast::TypeRef, checker: &Checker<'_>) -> Type {
    use corvid_ast::TypeRef;
    match tr {
        TypeRef::Named { name, .. } => {
            let declared = checker
                .symbols
                .lookup_def(&name.name)
                .filter(|id| checker.symbols.get(*id).kind == corvid_resolve::DeclKind::Type);
            Type::builtin_named(&name.name, declared.is_some())
                .unwrap_or_else(|| declared.map(Type::Struct).unwrap_or(Type::Unknown))
        }
        TypeRef::Generic { name, args, .. } if args.len() == 1 => {
            let inner = type_ref_to_type_readonly(&args[0], checker);
            match name.name.as_str() {
                "List" => Type::List(Box::new(inner)),
                "Stream" => Type::Stream(Box::new(inner)),
                "Option" => Type::Option(Box::new(inner)),
                "Grounded" => Type::Grounded(Box::new(inner)),
                "Partial" => Type::Partial(Box::new(inner)),
                "ResumeToken" => Type::ResumeToken(Box::new(inner)),
                "Upload" => Type::Upload(Box::new(inner)),
                "Page" => Type::Page(Box::new(inner)),
                "Conflict" => Type::Conflict(Box::new(inner), crate::types::ConflictCases::ALL),
                "Ranked" => Type::Ranked(Box::new(inner)),
                _ => Type::Unknown,
            }
        }
        _ => Type::Unknown,
    }
}

fn imported_type_fields(
    module: &corvid_resolve::ResolvedModule,
    def_id: DefId,
) -> Option<(&str, &[corvid_ast::Field])> {
    module.file.decls.iter().find_map(|decl| match decl {
        corvid_ast::Decl::Type(t)
            if module
                .resolved
                .symbols
                .lookup_def(&t.name.name)
                .is_some_and(|id| id == def_id) =>
        {
            Some((t.name.name.as_str(), t.fields.as_slice()))
        }
        _ => None,
    })
}

/// Fingerprint a replay pattern for duplicate-arm detection. Two
/// patterns collide when their `(kind, name)` pairs match — the
/// capture name and tool-arg capture name don't affect matchability
/// (they're just bindings), but a literal tool-arg string does.
fn replay_pattern_fingerprint(pattern: &ReplayPattern) -> String {
    match pattern {
        ReplayPattern::Llm { prompt, .. } => format!("llm({prompt:?})"),
        ReplayPattern::Tool { tool, arg, .. } => {
            let arg_fp = match arg {
                ToolArgPattern::Wildcard { .. } => "_".into(),
                ToolArgPattern::Capture { .. } => "_".into(),
                ToolArgPattern::StringLit { value, .. } => format!("{value:?}"),
            };
            format!("tool({tool:?}, {arg_fp})")
        }
        ReplayPattern::Approve { label, .. } => format!("approve({label:?})"),
    }
}

/// Unify an arm body's type into the running join for the replay
/// expression. On the first arm, sets `joined` to the arm type. On
/// subsequent arms, checks assignability both ways; if they don't
/// unify, records a `ReplayArmTypeMismatch` error and keeps the
/// earlier type so later arms compare against a stable anchor.
fn unify_replay_arm_type(
    joined: &mut Option<Type>,
    arm_ty: Type,
    errors: &mut Vec<TypeError>,
    types: &std::collections::HashMap<corvid_resolve::DefId, &corvid_ast::TypeDecl>,
    arm: &ReplayArm,
    context: &str,
) {
    match joined {
        None => {
            *joined = Some(arm_ty);
        }
        Some(existing) => {
            if !arm_ty.is_assignable_to(existing) && !existing.is_assignable_to(&arm_ty) {
                errors.push(TypeError::new(
                    TypeErrorKind::ReplayArmTypeMismatch {
                        expected: super::type_name_in(types, &existing),
                        got: super::type_name_in(types, &arm_ty),
                        context: context.to_string(),
                    },
                    arm.body.span(),
                ));
            }
        }
    }
}

fn unify_replay_arm_type_for_else(
    joined: &mut Option<Type>,
    else_ty: Type,
    errors: &mut Vec<TypeError>,
    types: &std::collections::HashMap<corvid_resolve::DefId, &corvid_ast::TypeDecl>,
    else_body: &Expr,
) {
    match joined {
        None => {
            *joined = Some(else_ty);
        }
        Some(existing) => {
            if !else_ty.is_assignable_to(existing) && !existing.is_assignable_to(&else_ty) {
                errors.push(TypeError::new(
                    TypeErrorKind::ReplayArmTypeMismatch {
                        expected: super::type_name_in(types, &existing),
                        got: super::type_name_in(types, &else_ty),
                        context: "the `else` arm".into(),
                    },
                    else_body.span(),
                ));
            }
        }
    }
}

/// Whether a `Float` holds `n` exactly: every whole number within 2^53,
/// and beyond it only those the conversion does not round.
pub(crate) fn int_is_exact_float(n: i64) -> bool {
    let float = n as f64;
    float >= -(2f64.powi(63)) && float < 2f64.powi(63) && float as i64 == n
}

