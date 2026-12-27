//! `Type.field.check(value)`: asking a field's rule before a value is
//! stored (`docs/proposals/ask-a-rule-before-storing.md`).
//!
//! A field that carries a `where` rule can be asked whether it takes a
//! value: `Person.name.check(text)` is `Result<String, Refused>`, `Ok`
//! with the value when the rule takes it and `Err` with a `Refused` when
//! it does not. The field is named through its type, the one place the
//! rule is declared, so a program never writes the rule a second time.
//!
//! What this file decides: that the receiver is a field of a record or a
//! table, that the field declares a rule, that a refusal may show the
//! value, and that the value is of the field's type. The call is then
//! recorded for lowering, which never resolves the field again.

use super::json_methods::receiver_display_name;
use super::Checker;
use crate::builtin_methods::RULE_CHECK_METHOD;
use crate::errors::{TypeError, TypeErrorKind, TypeWarning, TypeWarningKind};
use crate::type_receiver::{field_of_type_receiver, TypeReceiver};
use crate::types::Type;
use corvid_ast::{Decl, Expr, Field, Ident, Span};
use corvid_resolve::{DefId, ResolvedModule};

impl<'a> Checker<'a> {
    /// `Person.name.check(value)`: when the receiver names a field
    /// through its type and the method is `check`, check the call as a
    /// question to that field's rule. Returns `None` for anything else,
    /// so ordinary method dispatch continues.
    pub(super) fn check_rule_check_call(&mut self, target: &Expr, method: &Ident, args: &[Expr], span: Span) -> Option<Type> {
        if method.name != RULE_CHECK_METHOD {
            return None;
        }
        let asked = field_of_type_receiver(target, self.bindings, self.symbols, self.module_resolution)?;
        let owner_name = receiver_display_name(asked.owner_expr);
        let slot = format!("{owner_name}.{}", asked.field.name);
        let refused = Type::Result(Box::new(Type::Unknown), Box::new(Type::Refused));
        let give_up = |checker: &mut Self| {
            for arg in args {
                let _ = checker.check_expr(arg);
            }
            Some(refused.clone())
        };

        // The record or table that declares the field, and the field.
        let (owner, declared, module) = match asked.owner {
            TypeReceiver::Local(def_id) => (Type::Struct(def_id), self.types_by_id.get(&def_id).and_then(|decl| record_field(&decl.fields, &asked.field.name)), None),
            TypeReceiver::Imported { module, def_id } => {
                let name = module.resolved.symbols.get(def_id).name.clone();
                (self.imported_named_type(module, def_id, &name), imported_record_field(module, def_id, &asked.field.name), Some(module))
            }
        };
        let Some(declared) = declared.cloned() else {
            let nearest = self
                .fields_of(asked.owner)
                .and_then(|names| crate::errors::nearest_name(&asked.field.name, names.iter().map(String::as_str)));
            self.errors.push(TypeError::new(
                TypeErrorKind::UnknownField { struct_name: owner_name, field: asked.field.name.clone(), nearest },
                asked.field.span,
            ));
            return give_up(self);
        };
        // The declaration's own check already reported a bad field type;
        // resolving it again must not repeat that.
        let mark = self.errors.len();
        let field_ty = match module {
            Some(module) => self.imported_type_ref_to_type(&declared.ty, module),
            None => self.type_ref_to_type(&declared.ty),
        };
        self.errors.truncate(mark);

        let cannot = |why: &str, hint: String| TypeErrorKind::RuleCannotBeAsked { slot: slot.clone(), why: why.to_string(), hint };
        if declared.refinement.is_none() {
            self.errors.push(TypeError::new(
                cannot(
                    "the field declares no rule",
                    format!("write a rule on the field, such as `{}: {} where ...`, or use the value as it is", asked.field.name, self.type_name(&field_ty)),
                ),
                span,
            ));
            return give_up(self);
        }
        // A refusal shows the value it refused, as text.
        if field_ty.mentions_secret() {
            self.errors.push(TypeError::new(
                cannot(
                    "the field holds a `Secret`, and a refusal shows the value it refused; a secret is never shown",
                    "check the secret with your own condition, and answer without its text".to_string(),
                ),
                span,
            ));
            return give_up(self);
        }
        if field_ty.mentions(&|ty| matches!(ty, Type::Tainted(_))) {
            self.errors.push(TypeError::new(
                cannot(
                    "the field holds `Tainted` text, and a refusal would show it as plain text; this is not built yet",
                    "check the value with your own condition for now".to_string(),
                ),
                span,
            ));
            return give_up(self);
        }

        let label = format!("{slot}.{RULE_CHECK_METHOD}");
        if args.len() != 1 {
            self.errors.push(TypeError::new(TypeErrorKind::ArityMismatch { callee: label, expected: 1, got: args.len() }, span));
            return give_up(self);
        }
        let got = self.check_expr_as(&args[0], Some(&field_ty));
        if !got.is_assignable_to(&field_ty) {
            self.errors.push(TypeError::new(self.mismatch(&field_ty, &got, format!("argument to `{label}`")), args[0].span()));
        }
        // The file's own `Refused` hides the built-in one this returns.
        if self.named_type_to_type("Refused", method.span) != Type::Refused {
            self.warnings.push(TypeWarning::new(TypeWarningKind::BuiltinTypeHidden { name: "Refused".to_string() }, method.span));
        }
        self.rule_checks.insert(method.span, (owner, asked.field.name.clone()));
        Some(Type::Result(Box::new(field_ty), Box::new(Type::Refused)))
    }

    /// The names of the fields the type `owner` declares, for "did you
    /// mean".
    fn fields_of(&self, owner: TypeReceiver<'_>) -> Option<Vec<String>> {
        let names = |fields: &[Field]| fields.iter().map(|field| field.name.name.clone()).collect();
        match owner {
            TypeReceiver::Local(def_id) => self.types_by_id.get(&def_id).map(|decl| names(&decl.fields)),
            TypeReceiver::Imported { module, def_id } => imported_record_fields(module, def_id).map(names),
        }
    }
}

fn record_field<'d>(fields: &'d [Field], name: &str) -> Option<&'d Field> {
    fields.iter().find(|field| field.name.name == name)
}

/// The fields of the record or table `def_id` declares in an imported
/// `module`.
fn imported_record_fields(module: &ResolvedModule, def_id: DefId) -> Option<&[Field]> {
    let is = |name: &str| module.resolved.symbols.lookup_def(name) == Some(def_id);
    module.file.decls.iter().find_map(|decl| match decl {
        Decl::Type(declared) if is(&declared.name.name) => Some(declared.fields.as_slice()),
        Decl::Table(table) if is(&table.name().name) => Some(table.record.fields.as_slice()),
        _ => None,
    })
}

fn imported_record_field<'m>(module: &'m ResolvedModule, def_id: DefId, name: &str) -> Option<&'m Field> {
    record_field(imported_record_fields(module, def_id)?, name)
}
