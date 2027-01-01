//! Named struct literal checking (slice 45n).
//!
//! `Decision { refund: true, amount, ..base }` — every declared
//! field must be provided exactly once, either explicitly, by
//! shorthand (`amount` reads the local of that name), or through
//! the `..base` update spread (which must be the same struct
//! type). A bare `..` (no expression) is only meaningful when the
//! statement parser reinterprets the literal as a destructuring
//! pattern; reaching the checker as an EXPRESSION is an error.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Expr, Ident, Span, StructLiteralField};
use corvid_resolve::{Binding, DeclKind};

/// A value the compiler knows without running the program.
enum Constant<'e> {
    Int(i64),
    Text(&'e str),
    /// A number written with a decimal point, read from its digits.
    Decimal(corvid_decimal::Decimal),
}

/// The constant an expression is, when it is written in the program:
/// `500`, `-3`, `20 + 40`, `"dune"`, `0.009`, `-2.50`. An `Int` is
/// evaluated by the one constant evaluator (`constant_int`).
fn constant_value(expr: &Expr) -> Option<Constant<'_>> {
    match expr {
        Expr::Literal { value: corvid_ast::Literal::String(text), .. } => Some(Constant::Text(text)),
        // A rule on an `Option<T>` is said of the value it holds
        // (`Type::ruled`): `Some("")` is the constant `""`, and `None`
        // passes, as it is no constant here.
        Expr::Call { callee, args, .. } if matches!(&**callee, Expr::Ident { name, .. } if name.name == "Some") => match args.as_slice() {
            [inner] => constant_value(inner),
            _ => None,
        },
        _ => match super::constant_int::constant_int(expr) {
            super::constant_int::ConstantInt::Value(n) => Some(Constant::Int(n)),
            _ => constant_decimal(expr).map(Constant::Decimal),
        },
    }
}

/// The decimal a signed number literal with a point is, by its digits:
/// `0.009`, `-2.50`. Arithmetic on decimals is checked when it runs.
fn constant_decimal(expr: &Expr) -> Option<corvid_decimal::Decimal> {
    match expr {
        Expr::Literal { value: value @ corvid_ast::Literal::Float { .. }, .. } => {
            corvid_decimal::Decimal::parse(&crate::builtin_methods::number_literal_text(value)?).ok()
        }
        Expr::UnOp { op: corvid_ast::UnaryOp::Pos, operand, .. } => constant_decimal(operand),
        Expr::UnOp { op: corvid_ast::UnaryOp::Neg, operand, .. } => constant_decimal(operand).map(|value| value.negate()),
        _ => None,
    }
}

impl<'a> Checker<'a> {
    /// A constant given to a refined field must hold the refinement
    /// (B09): `Search("dune", 500)` against `between(1, 50)` is caught
    /// here, and a computed value is checked when the record is built.
    pub(super) fn check_constant_refinement(&mut self, type_name: &str, field: &corvid_ast::Field, value: &Expr) {
        let Some(refinement) = &field.refinement else { return };
        if let Some((shown, measured)) = constant_outside(refinement, value) {
            self.errors.push(TypeError::new(
                TypeErrorKind::RefinementOutOfRange {
                    type_name: type_name.to_string(),
                    field: field.name.name.clone(),
                    rule: refinement.clone(),
                    measured,
                    value: shown,
                    in_test: self.in_test_body,
                },
                value.span(),
            ));
        }
    }

    /// A constant argument outside its parameter's refinement is a
    /// compile error, by the rule a refined field's constant follows.
    pub(super) fn check_constant_argument(&mut self, callable: &str, param: &corvid_ast::Param, value: &Expr) {
        let Some(refinement) = &param.refinement else { return };
        if let Some((shown, measured)) = constant_outside(refinement, value) {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArgumentOutOfRange {
                    callable: callable.to_string(),
                    param: param.name.name.clone(),
                    rule: refinement.clone(),
                    measured,
                    value: shown,
                },
                value.span(),
            ));
        }
    }

    pub(super) fn check_struct_literal(
        &mut self,
        name: &Ident,
        fields: &[StructLiteralField],
        spread: Option<&Expr>,
        rest: bool,
        span: Span,
    ) -> Type {
        let invalid = |message: &str| TypeErrorKind::StructLiteralInvalid {
            type_name: name.name.clone(),
            message: message.into(),
        };

        if rest {
            self.errors.push(TypeError::new(
                invalid("bare `..` is only valid when destructuring — as an expression, fill the remaining fields or spread `..base`"),
                span,
            ));
        }

        // The name must resolve to a RECORD type declaration
        // (aliases expand transparently to their record target).
        let def_id = match self.bindings.get(&name.span) {
            Some(Binding::Decl(id)) => *id,
            _ => {
                self.errors.push(TypeError::new(
                    invalid("the name does not resolve to a type declaration"),
                    name.span,
                ));
                for f in fields {
                    if let Some(v) = &f.value {
                        let _ = self.check_expr(v);
                    }
                }
                if let Some(s) = spread {
                    let _ = self.check_expr(s);
                }
                return Type::Unknown;
            }
        };
        let record_ty = match self.symbols.get(def_id).kind {
            DeclKind::Type => self.expand_possible_alias(def_id, name.span),
            // A name brought in with `use`, which another file declares.
            DeclKind::ImportedUse => self.imported_use_type_to_type(&name.name, name.span),
            _ => {
                self.errors.push(TypeError::new(
                    invalid("the name resolves to a declaration that is not a type"),
                    name.span,
                ));
                return Type::Unknown;
            }
        };
        let (ty_decl, module) = match (self.declared_type(&record_ty), &record_ty) {
            (Some(declared), _) => declared,
            (None, Type::Unknown) => return Type::Unknown,
            (None, other) => {
                self.errors.push(TypeError::new(
                    invalid(&format!(
                        "`{}` is not a record type (it aliases `{}`)",
                        name.name,
                        self.type_name(&other)
                    )),
                    name.span,
                ));
                return Type::Unknown;
            }
        };
        if !ty_decl.variants.is_empty() {
            self.errors.push(TypeError::new(
                invalid("sum types are constructed with `Variant(...)`, not `{ ... }`"),
                name.span,
            ));
            return Type::Unknown;
        }

        // Check each provided field once, against its declared type.
        let decl_fields: Vec<(String, corvid_ast::TypeRef)> = ty_decl
            .fields
            .iter()
            .map(|f| (f.name.name.clone(), f.ty.clone()))
            .collect();
        let mut provided: Vec<&str> = Vec::with_capacity(fields.len());
        for f in fields {
            if provided.iter().any(|p| *p == f.name.name) {
                self.errors.push(TypeError::new(
                    invalid(&format!("field `{}` is provided twice", f.name.name)),
                    f.span,
                ));
                continue;
            }
            let Some((_, field_tr)) = decl_fields.iter().find(|(n, _)| *n == f.name.name) else {
                // A misspelt field is offered the declared one it is
                // nearest, as reading `b.pagse` is offered `pages`.
                let nearest = crate::errors::nearest_name(&f.name.name, decl_fields.iter().map(|(n, _)| n.as_str()));
                let suggestion = nearest.map(|nearest| format!("; did you mean `{nearest}`?")).unwrap_or_default();
                self.errors.push(TypeError::new(
                    invalid(&format!(
                        "`{}` has no field named `{}`{suggestion}",
                        name.name, f.name.name
                    )),
                    f.span,
                ));
                if let Some(v) = &f.value {
                    let _ = self.check_expr(v);
                }
                continue;
            };
            let field_ty = self.field_type_in(field_tr, module);
            if let (Some(value), Some(declared)) = (&f.value, ty_decl.fields.iter().find(|d| d.name.name == f.name.name)) {
                self.check_constant_refinement(&name.name, declared, value);
            }
            let got = match &f.value {
                Some(v) => self.check_expr_as(v, Some(&field_ty)),
                // Shorthand: the resolver bound the field name to a
                // local read, held to every rule a read is.
                // Its type is recorded at the name, as a read's is at the
                // read, so lowering gives the field the local's type and
                // ownership holds the value the record takes.
                None => {
                    let read = match self.bindings.get(&f.name.span).cloned() {
                        Some(Binding::Local(lid)) => self.read_local(lid, &f.name.name, f.name.span),
                        _ => Type::Unknown,
                    };
                    self.types.insert(f.name.span, read.clone());
                    read
                }
            };
            if !got.is_assignable_to(&field_ty) {
                self.errors.push(TypeError::new(
                    self.mismatch(&field_ty, &got, format!("field `{}` of `{}`", f.name.name, name.name)),
                    f.span,
                ));
            }
            self.record_if_grounded_coercion(&got, &field_ty, f.value.as_ref().map_or(f.name.span, Expr::span));
            provided.push(&f.name.name);
        }

        // Coverage: spread fills whatever was not named; without a
        // spread every declared field is required.
        match spread {
            Some(s) => {
                let spread_ty = self.check_expr(s);
                // A grounded record is a base too (grounded reads GR-2):
                // its fields are copied into a new, plain record, which
                // drops their sources, so it is recorded as the coercion
                // it is, and a `@grounded_pure` agent is refused it.
                let grounded_base = matches!(&spread_ty, Type::Grounded(inner) if **inner == record_ty);
                if grounded_base {
                    self.record_if_grounded_coercion(&spread_ty, &record_ty, s.span());
                }
                let matches = grounded_base
                    || spread_ty == record_ty
                    || matches!(spread_ty, Type::Unknown);
                if !matches {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: name.name.clone(),
                            got: self.type_name(&spread_ty),
                            context: format!("`..base` spread of `{}`", name.name),
                        },
                        s.span(),
                    ));
                }
            }
            None => {
                // A table row may leave out `revision`; it is then 0,
                // a row never stored (B09).
                let is_table = module.is_none() && crate::table_decl(self.file, ty_decl.span).is_some();
                let missing: Vec<&str> = decl_fields
                    .iter()
                    .map(|(n, _)| n.as_str())
                    .filter(|n| !provided.contains(n))
                    .filter(|n| !(is_table && *n == corvid_ast::TableDecl::REVISION_FIELD))
                    .collect();
                if !missing.is_empty() {
                    self.errors.push(TypeError::new(
                        invalid(&format!(
                            "missing field(s) `{}` — name them or fill from a base with `..base`",
                            missing.join("`, `")
                        )),
                        span,
                    ));
                }
            }
        }

        record_ty
    }
}

/// `value` as shown in a message, when it is a constant `refinement`
/// refuses; `None` for a value that is admitted or not a constant.
fn constant_outside(refinement: &corvid_ast::Refinement, value: &Expr) -> Option<(String, corvid_ast::Measured)> {
    use corvid_ast::Measured;
    // A calc rule is run, not read: the compiler runs it on constants
    // after lowering (calcs at compile time), with the calc's own answer.
    if refinement.calc().is_some() {
        return None;
    }
    let (admitted, shown, measured) = match constant_value(value)? {
        Constant::Int(n) => (refinement.admits_int(n), n.to_string(), Measured::Number),
        Constant::Text(text) => (refinement.admits_text(text), format!("{text:?}"), Measured::Characters),
        Constant::Decimal(value) => (refinement.admits_decimal(&value), value.to_string(), Measured::Number),
    };
    (!admitted).then_some((shown, measured))
}

