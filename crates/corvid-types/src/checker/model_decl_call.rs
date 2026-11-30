//! Calls on a declared `model` (embeddings E1): `text_small.embed(text)`
//! gives the model's `Embedding<text_small>`. A model is otherwise routed to
//! by prompts, never called, so any other name on it is refused.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Expr, Ident, Span};
use corvid_resolve::{Binding, DeclKind};

impl<'a> Checker<'a> {
    /// `model.name(args)` where `model` is a declared model; `None` when the
    /// target is not one.
    pub(super) fn check_declared_model_call(&mut self, target: &Expr, field: &Ident, args: &[Expr], span: Span) -> Option<Type> {
        let Expr::Ident { name: model, .. } = target else { return None };
        let Some(Binding::Decl(id)) = self.bindings.get(&model.span) else { return None };
        if self.symbols.get(*id).kind != DeclKind::Model {
            return None;
        }
        let declared = self.models_by_id.get(id).copied()?;
        let arg_types: Vec<(Type, Span)> = args.iter().map(|arg| (self.check_expr(arg), arg.span())).collect();
        let refuse = |checker: &mut Self, reason: String| {
            checker.errors.push(TypeError::new(TypeErrorKind::ModelNotCallable { model: model.name.clone(), reason }, span));
            Type::Unknown
        };
        if field.name != "embed" {
            return Some(refuse(
                self,
                format!("a model has no `{}`; prompts route to it, and an embedding model has `embed(text)`", field.name),
            ));
        }
        let has = |name: &str| declared.fields.iter().any(|f| f.name.name == name);
        if !has("embeds") {
            return Some(refuse(self, "it does not say `embeds: N`, so it is not an embedding model".to_string()));
        }
        if !(has("provider") && has("name")) {
            return Some(refuse(self, "it does not say `provider:` and `name:`, so no provider serves it".to_string()));
        }
        // What a call costs changes what a program spends, so it is
        // declared, never assumed to be nothing.
        if !has("effects") {
            return Some(refuse(
                self,
                "it does not say `effects:`, so what an `embed` call costs is unknown; declare an effect with its cost and name it".to_string(),
            ));
        }
        let embedding = self.embedding_type(model);
        let [(given, arg_span)] = arg_types.as_slice() else {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch { callee: format!("{}.embed", model.name), expected: 1, got: arg_types.len() },
                span,
            ));
            return Some(embedding);
        };
        if !given.untainted().is_assignable_to(&Type::String) && !matches!(given, Type::Unknown) {
            self.errors.push(TypeError::new(
                TypeErrorKind::TypeMismatch {
                    expected: "String".into(),
                    got: self.type_name(&given),
                    context: format!("the text `{}.embed` embeds", model.name),
                },
                *arg_span,
            ));
        }
        Some(embedding)
    }
}
