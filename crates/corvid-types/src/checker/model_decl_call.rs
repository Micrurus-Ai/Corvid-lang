//! Calls on a declared `model`: `text_small.embed(text)` gives the model's
//! `Embedding<text_small>` (embeddings E1), and `scribe.transcribe(audio)`
//! a `Stream<Segment>` (AI breadth B1). A model has only the methods it
//! declares (`embeds: N`, `transcribes: true`); prompts otherwise route to
//! it, so any other name on it is refused, naming what it does declare.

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
        let has = |name: &str| declared.fields.iter().any(|f| f.name.name == name);
        let transcribes = declared
            .fields
            .iter()
            .any(|f| f.name.name == "transcribes" && matches!(f.value, corvid_ast::DimensionValue::Bool(true)));
        // What the model declares it does decides its methods (AI breadth
        // B1), so a wrong call says what the method needs and what the
        // model does have.
        let capabilities: Vec<&str> = [(has("embeds"), "`embed(text)`"), (transcribes, "`transcribe(audio)`"), (has("speaks"), "`speak(text)`"), (has("draws"), "`draw(prompt)`")]
            .into_iter()
            .filter_map(|(declared, method)| declared.then_some(method))
            .collect();
        let what_it_has = if capabilities.is_empty() { "prompts route to it".to_string() } else { format!("it has {}", capabilities.join(" and ")) };
        let refusal = match field.name.as_str() {
            "embed" if !has("embeds") => Some(format!("it is not an embedding model: `embed(text)` needs `embeds: N`; {what_it_has}")),
            "transcribe" if !transcribes => {
                Some(format!("it is not a transcription model: `transcribe(audio)` needs `transcribes: true`; {what_it_has}"))
            }
            "speak" if !has("speaks") => Some(format!("it is not a speech model: `speak(text)` needs `speaks:` and a format; {what_it_has}")),
            "draw" if !has("draws") => Some(format!("it is not an image model: `draw(prompt)` needs `draws:` and a format; {what_it_has}")),
            "embed" | "transcribe" | "speak" | "draw" => None,
            other => Some(format!("a model has no `{other}`; {what_it_has}")),
        };
        if let Some(reason) = refusal {
            return Some(refuse(self, reason));
        }
        if !(has("provider") && has("name")) {
            return Some(refuse(self, "it does not say `provider:` and `name:`, so no provider serves it".to_string()));
        }
        // What a call costs changes what a program spends, so it is
        // declared, never assumed to be nothing.
        if !has("effects") {
            return Some(refuse(
                self,
                format!("it does not say `effects:`, so what a `{}` call costs is unknown; declare an effect with its cost and name it", field.name),
            ));
        }
        if field.name == "transcribe" {
            return Some(self.check_transcribe(&model.name, field, &arg_types, span));
        }
        if field.name == "speak" {
            return Some(self.check_speak(&model.name, &arg_types, span));
        }
        if field.name == "draw" {
            return Some(self.check_draw(&model.name, &arg_types, span));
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

impl<'a> Checker<'a> {
    /// `narrator.speak(text)` (AI breadth B2): one text, and the speech
    /// comes back as `Bytes` in the model's declared format.
    fn check_speak(&mut self, model: &str, arg_types: &[(Type, Span)], span: Span) -> Type {
        let [(given, arg_span)] = arg_types else {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch { callee: format!("{model}.speak"), expected: 1, got: arg_types.len() },
                span,
            ));
            return Type::Bytes;
        };
        if !given.untainted().is_assignable_to(&Type::String) && !matches!(given, Type::Unknown) {
            self.errors.push(TypeError::new(
                TypeErrorKind::TypeMismatch { expected: "String".into(), got: self.type_name(given), context: format!("the text `{model}.speak` says") },
                *arg_span,
            ));
        }
        Type::Bytes
    }

    /// `painter.draw(prompt)` (AI breadth B3): one prompt, which instructs a
    /// model as a prompt does, so text someone else wrote reaches it only
    /// through `trusted(...)`. The image comes back as `Bytes`.
    fn check_draw(&mut self, model: &str, arg_types: &[(Type, Span)], span: Span) -> Type {
        let [(given, arg_span)] = arg_types else {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch { callee: format!("{model}.draw"), expected: 1, got: arg_types.len() },
                span,
            ));
            return Type::Bytes;
        };
        if matches!(given, Type::Unknown) || given.is_assignable_to(&Type::String) {
            return Type::Bytes;
        }
        let context = if given.untainted().is_assignable_to(&Type::String) {
            format!("the prompt `{model}.draw` draws, which instructs a model: text someone else wrote reaches it only through `trusted(...)`")
        } else {
            format!("the prompt `{model}.draw` draws")
        };
        self.errors.push(TypeError::new(TypeErrorKind::TypeMismatch { expected: "String".into(), got: self.type_name(given), context }, *arg_span));
        Type::Bytes
    }
}
