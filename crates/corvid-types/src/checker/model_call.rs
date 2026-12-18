//! Typing a call to an imported model file (B51): each argument against the
//! input it fills, from the signature the file declares, so a shape that
//! does not fit is a compile error whenever its sizes are known.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::model_table::ModelDeclaration;
use crate::types::Type;
use corvid_ast::{Expr, Span};
use corvid_models::Dim;
use std::collections::HashMap;

impl<'a> Checker<'a> {
    pub(super) fn check_model_call(&mut self, model: &str, loaded: ModelDeclaration, args: &[Expr], span: Span) -> Type {
        let mismatch = |problem: String| TypeErrorKind::ModelCallMismatch { model: model.to_string(), problem };
        let (signature, sha256) = match loaded {
            ModelDeclaration::Tensors { signature, sha256 } => (signature, sha256),
            ModelDeclaration::Language => {
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                self.errors.push(TypeError::new(
                    TypeErrorKind::ModelNotCallable {
                        model: model.to_string(),
                        reason: format!("a language model answers prompts routed to it, as `route: _ -> {model}`"),
                    },
                    span,
                ));
                return Type::Unknown;
            }
            ModelDeclaration::Speech => {
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                self.errors.push(TypeError::new(
                    TypeErrorKind::ModelNotCallable {
                        model: model.to_string(),
                        reason: format!("a speech model is used through `{model}.transcribe(audio)`"),
                    },
                    span,
                ));
                return Type::Unknown;
            }
            ModelDeclaration::Tokenizer => {
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                self.errors.push(TypeError::new(
                    TypeErrorKind::ModelNotCallable {
                        model: model.to_string(),
                        reason: format!("a tokenizer is used through `{model}.encode(text)`, `{model}.decode(ids)` or `{model}.count(text)`"),
                    },
                    span,
                ));
                return Type::Unknown;
            }
            ModelDeclaration::Reranker => {
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                self.errors.push(TypeError::new(
                    TypeErrorKind::ModelNotCallable {
                        model: model.to_string(),
                        reason: format!("a reranker is used through `{model}.rerank(query, items, fn (item) -> text)`"),
                    },
                    span,
                ));
                return Type::Unknown;
            }
            ModelDeclaration::Embedder { .. } => {
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                self.errors.push(TypeError::new(
                    TypeErrorKind::ModelNotCallable { model: model.to_string(), reason: format!("an embedding model is used through `{model}.embed(text)`") },
                    span,
                ));
                return Type::Unknown;
            }
        };
        let arg_types: Vec<(Type, Span)> = args.iter().map(|arg| (self.check_expr(arg), arg.span())).collect();
        let result = match model_result_type(model, &signature, &sha256, self.model_output_names(model)) {
            Ok(result) => result,
            Err(reason) => {
                self.errors.push(TypeError::new(TypeErrorKind::ModelNotCallable { model: model.to_string(), reason }, span));
                return Type::Unknown;
            }
        };
        if arg_types.len() != signature.inputs.len() {
            self.errors.push(TypeError::new(
                mismatch(format!(
                    "it takes {} input{} ({}), but was given {}",
                    signature.inputs.len(),
                    if signature.inputs.len() == 1 { "" } else { "s" },
                    signature.inputs.iter().map(|input| format!("`{}`: {}", input.name, input.type_text())).collect::<Vec<_>>().join(", "),
                    arg_types.len()
                )),
                span,
            ));
        }
        // A named dimension is one size within the call: two inputs that
        // both say `batch` must agree whenever both sizes are known.
        let mut named: HashMap<String, (u64, String)> = HashMap::new();
        for (spec, (ty, arg_span)) in signature.inputs.iter().zip(&arg_types) {
            let Type::Tensor { element, shape } = ty else {
                if !matches!(ty, Type::Unknown) {
                    self.errors.push(TypeError::new(
                        mismatch(format!("its input `{}` takes {}, but was given `{}`", spec.name, spec.type_text(), self.type_name(&ty))),
                        *arg_span,
                    ));
                }
                continue;
            };
            let given = corvid_models::tensor_type_text(*element, shape);
            if *element != spec.element || shape.len() != spec.shape.len() {
                self.errors.push(TypeError::new(
                    mismatch(format!("its input `{}` takes {}, but was given {given}", spec.name, spec.type_text())),
                    *arg_span,
                ));
                continue;
            }
            for (index, (want, have)) in spec.shape.iter().zip(shape).enumerate() {
                match (want, have) {
                    (Dim::Fixed(want), Dim::Fixed(have)) if want != have => {
                        self.errors.push(TypeError::new(
                            mismatch(format!(
                                "its input `{}` takes {}, but was given {given}: dimension {} is {want}, not {have}",
                                spec.name,
                                spec.type_text(),
                                index + 1
                            )),
                            *arg_span,
                        ));
                    }
                    (Dim::Named(name), Dim::Fixed(have)) if name != "?" => match named.get(name) {
                        Some((first, first_input)) if first != have => {
                            self.errors.push(TypeError::new(
                                mismatch(format!(
                                    "`{name}` is {first} in input `{first_input}` but {have} in input `{}`; one call gives a named dimension one size",
                                    spec.name
                                )),
                                *arg_span,
                            ));
                        }
                        Some(_) => {}
                        None => {
                            named.insert(name.clone(), (*have, spec.name.clone()));
                        }
                    },
                    // An open or named size is checked when the call runs.
                    _ => {}
                }
            }
        }
        result
    }

    /// `tok.encode(text)`, `tok.decode(ids)` or `tok.count(text)` on an
    /// imported tokenizer (B51 N2); any other name on a model is refused.
    pub(super) fn check_model_member_call(
        &mut self,
        model: &str,
        loaded: ModelDeclaration,
        member: &corvid_ast::Ident,
        args: &[Expr],
        span: Span,
    ) -> Type {
        // A reranker's text function is typed from its items, so its
        // arguments are checked in its own order.
        if matches!(loaded, ModelDeclaration::Reranker) {
            return self.check_rerank(model, member, args, span);
        }
        let arg_types: Vec<(Type, Span)> = args.iter().map(|arg| (self.check_expr(arg), arg.span())).collect();
        let refuse = |checker: &mut Self, reason: String| {
            checker.errors.push(TypeError::new(TypeErrorKind::ModelNotCallable { model: model.to_string(), reason }, span));
            Type::Unknown
        };
        match loaded {
            ModelDeclaration::Tensors { .. } => {
                return refuse(self, format!("a model has no `{}`; it is called with its inputs, as `{model}(...)`", member.name));
            }
            ModelDeclaration::Language => {
                return refuse(
                    self,
                    format!("a language model has no `{}`; it answers prompts routed to it, as `route: _ -> {model}`", member.name),
                );
            }
            ModelDeclaration::Speech => return self.check_transcribe(model, member, &arg_types, span),
            ModelDeclaration::Reranker => unreachable!("checked above"),
            ModelDeclaration::Embedder { dimension, sha256 } => {
                if member.name != "embed" {
                    return refuse(self, format!("an embedding model has no `{}`; it has `embed(text)`", member.name));
                }
                let embedding = Type::Embedding(super::types::local_embedding(model, dimension, &sha256));
                let [(given, arg_span)] = arg_types.as_slice() else {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::ArityMismatch { callee: format!("{model}.embed"), expected: 1, got: arg_types.len() },
                        span,
                    ));
                    return embedding;
                };
                if !matches!(given, Type::Unknown) && !given.untainted().is_assignable_to(&Type::String) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch { expected: "String".into(), got: self.type_name(given), context: format!("the text `{model}.embed` embeds") },
                        *arg_span,
                    ));
                }
                return embedding;
            }
            ModelDeclaration::Tokenizer => {}
        }
        let Some(operation) = corvid_models::TokenizerOperation::named(&member.name) else {
            return refuse(
                self,
                format!(
                    "a tokenizer has no `{}`; it has `encode(text)`, `decode(ids)` and `count(text)`",
                    member.name
                ),
            );
        };
        let callee = format!("{model}.{}", operation.name());
        if arg_types.len() != 1 {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch { callee, expected: 1, got: arg_types.len() },
                span,
            ));
            return tokenizer_result(operation);
        }
        let (given, arg_span) = &arg_types[0];
        match operation {
            corvid_models::TokenizerOperation::Encode | corvid_models::TokenizerOperation::Count => {
                if !given.is_assignable_to(&Type::String) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: "String".to_string(),
                            got: self.type_name(&given),
                            context: format!("argument to `{callee}`"),
                        },
                        *arg_span,
                    ));
                }
            }
            corvid_models::TokenizerOperation::Decode => {
                let fits = match given {
                    Type::Unknown => true,
                    Type::Tensor { element, shape } => {
                        matches!(element, corvid_models::ElementType::Int64 | corvid_models::ElementType::Int32)
                            && shape.len() == 1
                    }
                    _ => false,
                };
                if !fits {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::ModelCallMismatch {
                            model: model.to_string(),
                            problem: format!(
                                "`decode` takes one sequence of token ids, a `Tensor<Int64, [n]>` or `Tensor<Int32, [n]>`, but was given `{}`; decode a batch a row at a time",
                                self.type_name(&given)
                            ),
                        },
                        *arg_span,
                    ));
                }
            }
        }
        tokenizer_result(operation)
    }

    /// `listen.transcribe(audio)` on an imported speech model (Native model
    /// inference N4d): the audio is an `Upload<Audio>` or `Bytes`, and the
    /// transcript streams as `Segment`s, one as each window is decoded.
    pub(super) fn check_transcribe(&mut self, model: &str, member: &corvid_ast::Ident, arg_types: &[(Type, Span)], span: Span) -> Type {
        if member.name != "transcribe" {
            self.errors.push(TypeError::new(
                TypeErrorKind::ModelNotCallable {
                    model: model.to_string(),
                    reason: format!("a speech model has no `{}`; it has `transcribe(audio)`", member.name),
                },
                span,
            ));
            return Type::Unknown;
        }
        let transcript = Type::Stream(Box::new(Type::Segment));
        let [(given, arg_span)] = arg_types else {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch { callee: format!("{model}.transcribe"), expected: 1, got: arg_types.len() },
                span,
            ));
            return transcript;
        };
        let fits = matches!(given, Type::Unknown) || given.is_assignable_to(&Type::Bytes) || is_audio_upload(given);
        if !fits {
            self.errors.push(TypeError::new(
                TypeErrorKind::ModelCallMismatch {
                    model: model.to_string(),
                    problem: format!(
                        "`transcribe` takes the recording, an `Upload<Audio>` or `Bytes`, but was given `{}`",
                        self.type_name(&given)
                    ),
                },
                *arg_span,
            ));
        }
        transcript
    }

    /// `Tensor.float32(values, [1, 8])`: the values are a list of the
    /// element's Corvid type, and the shape a list whose integer literals
    /// are fixed sizes; any other size is open, checked when the call runs.
    pub(super) fn check_tensor_constructor(
        &mut self,
        element: corvid_models::ElementType,
        method: &str,
        args: &[Expr],
        params: &[Type],
    ) -> Type {
        for (arg, param) in args.iter().zip(params) {
            let got = self.check_expr_as(arg, Some(param));
            if !got.is_assignable_to(param) {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: self.type_name(&param),
                        got: self.type_name(&got),
                        context: format!("argument to `Tensor.{method}`"),
                    },
                    arg.span(),
                ));
            }
        }
        let Some(shape_arg) = args.get(1) else { return Type::Unknown };
        let Expr::List { items, .. } = shape_arg else {
            self.errors.push(TypeError::new(
                TypeErrorKind::ModelCallMismatch {
                    model: format!("Tensor.{method}"),
                    problem: "a tensor's shape is written as a list of its sizes, such as `[1, 8]`, so the compiler knows its rank".to_string(),
                },
                shape_arg.span(),
            ));
            return Type::Unknown;
        };
        let shape = items
            .iter()
            .map(|item| match item {
                Expr::Literal { value: corvid_ast::Literal::Int(n), .. } if *n >= 0 => Dim::Fixed(*n as u64),
                _ => Dim::Named("?".to_string()),
            })
            .collect();
        Type::Tensor { element, shape }
    }
}

/// What a call of the model imported as `model` returns: its one output's
/// tensor, or `model.Outputs`, a record with a field per output, typed as
/// the file declares them (Native model inference N6). Each field is named
/// by the import's `output "<name in the file>" as <name>` line, or else by
/// the file (model output names OM-1). The call and the type written as
/// `model.Outputs` both take it from here. An output whose file name cannot
/// be a field and that no line names is refused by name, never renamed.
pub(crate) fn model_result_type(
    model: &str,
    signature: &corvid_models::ModelSignature,
    sha256: &str,
    names: &[corvid_ast::ModelOutputName],
) -> Result<Type, String> {
    let tensor = |output: &corvid_models::TensorSpec| Type::Tensor { element: output.element, shape: output.shape.clone() };
    match signature.outputs.as_slice() {
        [] => Err("its file declares no outputs".to_string()),
        [output] => Ok(tensor(output)),
        outputs => {
            let mut fields = Vec::with_capacity(outputs.len());
            for output in outputs {
                let field = match names.iter().find(|line| line.file_name == output.name) {
                    Some(line) => line.name.name.clone(),
                    None if corvid_syntax::is_plain_name(&output.name) => output.name.clone(),
                    None => {
                        return Err(format!(
                            "its output `{}` cannot be a field name; name it on the import: output \"{}\" as <name>",
                            output.name, output.name
                        ))
                    }
                };
                if fields.iter().any(|(taken, _): &(String, Type)| *taken == field) {
                    return Err(format!("two of its outputs would be the field `{field}`; give one another name with an `output` line"));
                }
                fields.push((field, tensor(output)));
            }
            Ok(Type::ModelOutputs(crate::ModelOutputs { model: model.to_string(), sha256: sha256.to_owned(), fields }))
        }
    }
}

impl<'a> Checker<'a> {
    /// The `output` lines on this file's import of `model`.
    pub(super) fn model_output_names(&self, model: &str) -> &[corvid_ast::ModelOutputName] {
        self.file
            .decls
            .iter()
            .find_map(|decl| match decl {
                corvid_ast::Decl::Import(import)
                    if import.source == corvid_ast::ImportSource::Model
                        && import.alias.as_ref().is_some_and(|alias| alias.name == model) =>
                {
                    Some(import.model_outputs.as_slice())
                }
                _ => None,
            })
            .unwrap_or(&[])
    }

    /// Refuse, at the line, each `output` line that cannot name an output
    /// (model output names OM-1): a name the file does not have, a second
    /// line for one output, a model with one output, whose call returns the
    /// tensor itself, or a model not called with tensors. A field name two
    /// outputs would share is refused where the record is typed.
    pub(super) fn validate_model_output_names(&mut self, file: &corvid_ast::File) {
        for decl in &file.decls {
            let corvid_ast::Decl::Import(import) = decl else { continue };
            if import.source != corvid_ast::ImportSource::Model || import.model_outputs.is_empty() {
                continue;
            }
            let Some(alias) = &import.alias else { continue };
            let model = alias.name.as_str();
            let refuse = |checker: &mut Self, reason: String, span: Span| {
                checker.errors.push(TypeError::new(TypeErrorKind::ModelNotCallable { model: model.to_string(), reason }, span));
            };
            let Some(loaded) = self.models.and_then(|models| models.declaration(model)) else { continue };
            let ModelDeclaration::Tensors { signature, .. } = loaded else {
                refuse(self, "only a model called with tensors has outputs to name; remove the `output` lines".to_string(), import.model_outputs[0].span);
                continue;
            };
            let outputs: Vec<String> = signature.outputs.iter().map(|output| output.name.clone()).collect();
            if outputs.len() == 1 {
                refuse(
                    self,
                    "it has one output, so a call returns the tensor itself and there is no field to name; remove the `output` line".to_string(),
                    import.model_outputs[0].span,
                );
                continue;
            }
            let mut seen = std::collections::HashSet::new();
            for line in &import.model_outputs {
                if !outputs.contains(&line.file_name) {
                    let listed = outputs.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>().join(", ");
                    refuse(self, format!("its file has no output \"{}\"; its outputs are {listed}", line.file_name), line.span);
                } else if !seen.insert(line.file_name.clone()) {
                    refuse(self, format!("the output \"{}\" is named twice; keep one `output` line for it", line.file_name), line.span);
                }
            }
        }
    }
}

/// What a tokenizer operation returns: ids as a one-dimensional tensor
/// whose length is known when it runs, text, or a count.
fn tokenizer_result(operation: corvid_models::TokenizerOperation) -> Type {
    match operation {
        corvid_models::TokenizerOperation::Encode => Type::Tensor {
            element: corvid_models::ElementType::Int64,
            shape: vec![Dim::Named("tokens".to_string())],
        },
        corvid_models::TokenizerOperation::Decode => Type::String,
        corvid_models::TokenizerOperation::Count => Type::Int,
    }
}

/// An `Upload` whose format is audio. Corvid's upload format tags are
/// names only the contract reads, so every `Upload` reaches the checker
/// as one type; the audio is decoded by its content when it runs, and a
/// file that is not audio Corvid reads is refused then, by name.
fn is_audio_upload(ty: &Type) -> bool {
    matches!(ty, Type::Upload(_))
}

/// What a reranker scores in an item: the item itself, or the row inside a
/// search result (`Ranked<T>`, `Grounded<Ranked<T>>`), and whether the
/// item already carries a score, which a rerank replaces.
pub(crate) fn reranked_item(item: &Type) -> (Type, bool) {
    let inner = match item {
        Type::Grounded(inner) => inner.as_ref(),
        other => other,
    };
    match inner {
        Type::Ranked(row) => ((**row).clone(), true),
        _ => (item.clone(), false),
    }
}

impl<'a> super::Checker<'a> {
    /// `ranker.rerank(query, items, fn (item) -> text)` on an imported
    /// cross-encoder (AI breadth B4): the items best first, each with the
    /// reranker's score. Items that are search results keep their type with
    /// the new score, so a grounded result stays grounded; any other item
    /// becomes `Ranked<T>`.
    fn check_rerank(&mut self, model: &str, member: &corvid_ast::Ident, args: &[Expr], span: Span) -> Type {
        let refuse = |checker: &mut Self, reason: String| {
            checker.errors.push(TypeError::new(TypeErrorKind::ModelNotCallable { model: model.to_string(), reason }, span));
            Type::Unknown
        };
        if member.name != "rerank" {
            for arg in args {
                let _ = self.check_expr(arg);
            }
            return refuse(self, format!("a reranker has no `{}`; it has `rerank(query, items, fn (item) -> text)`", member.name));
        }
        let [query, items, text] = args else {
            for arg in args {
                let _ = self.check_expr(arg);
            }
            self.errors.push(TypeError::new(TypeErrorKind::ArityMismatch { callee: format!("{model}.rerank"), expected: 3, got: args.len() }, span));
            return Type::Unknown;
        };
        let mismatch = |problem: String| TypeErrorKind::ModelCallMismatch { model: model.to_string(), problem };
        let query_ty = self.check_expr(query);
        if !matches!(query_ty, Type::Unknown) && !query_ty.untainted().is_assignable_to(&Type::String) {
            let problem = format!("`rerank` takes the query as `String`, but was given `{}`", self.type_name(&query_ty));
            self.errors.push(TypeError::new(mismatch(problem), query.span()));
        }
        let items_ty = self.check_expr(items);
        let item = match &items_ty {
            Type::List(item) => (**item).clone(),
            Type::Unknown => Type::Unknown,
            other => {
                let problem = format!("`rerank` takes the items as a `List`, but was given `{}`", self.type_name(other));
                self.errors.push(TypeError::new(mismatch(problem), items.span()));
                Type::Unknown
            }
        };
        let (scored, rescored) = reranked_item(&item);
        let text_ty = self.check_expr_as(
            text,
            Some(&Type::Function { params: vec![scored.clone()], ret: Box::new(Type::String), effect: corvid_ast::Effect::Safe }),
        );
        match &text_ty {
            Type::Function { params, ret, .. } => {
                let param_fits = params.len() == 1 && (matches!(params[0], Type::Unknown) || matches!(scored, Type::Unknown) || params[0] == scored);
                let ret_fits = matches!(**ret, Type::Unknown) || ret.untainted().is_assignable_to(&Type::String);
                if !param_fits || !ret_fits {
                    let problem = format!(
                        "`rerank` takes a function from each `{}` to the text it scores, such as `fn (c) -> c.text`",
                        self.type_name(&scored)
                    );
                    self.errors.push(TypeError::new(mismatch(problem), text.span()));
                }
            }
            Type::Unknown => {}
            _ => {
                let problem = "`rerank` takes a function from each item to the text it scores, such as `fn (c) -> c.text`".to_string();
                self.errors.push(TypeError::new(mismatch(problem), text.span()));
            }
        }
        Type::List(Box::new(if rescored || matches!(item, Type::Unknown) { item } else { Type::Ranked(Box::new(item)) }))
    }
}
