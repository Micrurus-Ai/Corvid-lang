//! `check_prompt` — validates an entire prompt declaration,
//! including all five dispatch clauses (route / progressive /
//! rollout / ensemble / adversarial), stream modifiers, stage
//! chaining contracts, and the prompt body template.
//!
//! This is the largest single method in the type checker. It
//! enforces the invariants declared in docs/internals/effect-spec/13 and
//! emits the phase 20h dispatch-family errors.
//!
//! Extracted from `checker.rs` as part of Phase 20i responsibility
//! decomposition.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{DimensionValue, Ident, PromptDecl, TypeRef};
use corvid_resolve::Binding;

impl<'a> Checker<'a> {
    pub(super) fn check_prompt(&mut self, p: &PromptDecl) {
        self.check_prompt_history(p);
        self.check_placeholder_typos(p);
        let return_ty = self.type_ref_to_type(&p.return_ty);
        if p.params.iter().any(|param| matches!(param.ty, TypeRef::Function { .. }))
            && !matches!(return_ty, Type::String | Type::Unknown)
        {
            self.errors.push(TypeError::new(TypeErrorKind::TypeMismatch {
                expected: "String".into(), got: self.type_name(&return_ty),
                context: format!("return type of function-calling prompt `{}`", p.name.name),
            }, p.return_ty.span()));
        }
        self.check_prompt_answer_readable(p, &return_ty);
        // `with max_tokens N` bounds any prompt's answer; on a stream it is
        // also checked as the answer arrives.
        let has_stream_modifiers = p.stream.min_confidence.is_some()
            || p.stream.backpressure.is_some()
            || p.stream.escalate_to.is_some();

        if has_stream_modifiers && !matches!(return_ty, Type::Stream(_) | Type::Unknown) {
            self.errors.push(TypeError::new(
                TypeErrorKind::TypeMismatch {
                    expected: "Stream<T>".into(),
                    got: self.type_name(&return_ty),
                    context: format!("stream modifiers on prompt `{}`", p.name.name),
                },
                p.span,
            ));
        }

        if let Some(confidence) = p.stream.min_confidence {
            if !(0.0..=1.0).contains(&confidence) {
                self.errors.push(TypeError::with_guarantee(
                    TypeErrorKind::InvalidConfidence { value: confidence },
                    p.span,
                    "confidence.min_threshold",
                ));
            }
        }

        if let Some(span) = p.stream.batch {
            self.check_batch(p, &return_ty, span);
        }

        if let Some(span) = p.stream.provider_cache {
            self.check_provider_cache(p, span);
            self.check_cache_write_prices(p, span);
        }

        if let Some(model) = &p.stream.escalate_to {
            match self.bindings.get(&model.span) {
                Some(Binding::Decl(def_id)) => {
                    let entry = self.symbols.get(*def_id);
                    if !self.entry_kind_is_model(entry.kind, &model.name) {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::RouteTargetNotModel {
                                prompt: p.name.name.clone(),
                                target: model.name.clone(),
                                got_kind: format!("{:?}", entry.kind).to_lowercase(),
                            },
                            model.span,
                        ));
                    } else {
                        self.check_model_output_format(p, *def_id, model);
                    }
                }
                _ => {}
            }
        }

        if let Some(param_name) = &p.cites_strictly {
            match p.params.iter().find(|param| param.name.name == *param_name) {
                Some(param) => {
                    let param_ty = self.type_ref_to_type(&param.ty);
                    // A parameter that holds grounded values, such as
                    // `List<Grounded<String>>`, may be cited: the answer is
                    // checked against each (provenance through collections P1).
                    if !(matches!(param_ty, Type::Unknown) || param_ty.mentions(&|ty| matches!(ty, Type::Grounded(_)))) {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::PromptCitationRequiresGrounded {
                                prompt: p.name.name.clone(),
                                param: param_name.clone(),
                                got: self.type_name(&param_ty),
                            },
                            param.name.span,
                        ));
                    }
                }
                None => self.errors.push(TypeError::new(
                    TypeErrorKind::PromptCitationUnknownParam {
                        prompt: p.name.name.clone(),
                        param: param_name.clone(),
                    },
                    p.span,
                )),
            }
        }

        // Phase 20h slice C: validate each route arm.
        if let Some(route) = &p.route {
            // Bind the prompt's params into scope so guard expressions
            // can reference them — guards typically look like
            // `domain(question) == math` where `question` is a param.
            self.bind_params(&p.params);
            for arm in &route.arms {
                if let corvid_ast::RoutePattern::Guard(expr) = &arm.pattern {
                    let ty = self.check_expr(expr);
                    if !matches!(ty, Type::Bool | Type::Unknown) {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::RouteGuardNotBool {
                                prompt: p.name.name.clone(),
                                got: self.type_name(&ty),
                            },
                            expr.span(),
                        ));
                    }
                }
                // Model ref — must resolve to a Decl::Model.
                if let Some(Binding::Decl(def_id)) = self.bindings.get(&arm.model.span) {
                    let def_id = *def_id;
                    let entry = self.symbols.get(def_id);
                    if !self.entry_kind_is_model(entry.kind, &arm.model.name) {
                        let got = format!("{:?}", entry.kind).to_lowercase();
                        self.errors.push(TypeError::new(
                            TypeErrorKind::RouteTargetNotModel {
                                prompt: p.name.name.clone(),
                                target: arm.model.name.clone(),
                                got_kind: got,
                            },
                            arm.model.span,
                        ));
                    } else {
                        self.check_model_output_format(p, def_id, &arm.model);
                    }
                }
            }
        }

        // Phase 20h slice E: validate each progressive stage. Model
        // refs must be Models (reuse `RouteTargetNotModel` — the
        // underlying invariant is identical). Thresholds must be in
        // [0.0, 1.0] — a confidence outside that range is ill-formed.
        if let Some(chain) = &p.progressive {
            for stage in &chain.stages {
                if let Some(Binding::Decl(def_id)) = self.bindings.get(&stage.model.span) {
                    let def_id = *def_id;
                    let entry = self.symbols.get(def_id);
                    if !self.entry_kind_is_model(entry.kind, &stage.model.name) {
                        let got = format!("{:?}", entry.kind).to_lowercase();
                        self.errors.push(TypeError::new(
                            TypeErrorKind::RouteTargetNotModel {
                                prompt: p.name.name.clone(),
                                target: stage.model.name.clone(),
                                got_kind: got,
                            },
                            stage.model.span,
                        ));
                    } else {
                        self.check_model_output_format(p, def_id, &stage.model);
                    }
                }
                if let Some(t) = stage.threshold {
                    if !(0.0..=1.0).contains(&t) {
                        self.errors.push(TypeError::with_guarantee(
                            TypeErrorKind::InvalidConfidence { value: t },
                            stage.span,
                            "confidence.min_threshold",
                        ));
                    }
                }
            }
        }

        // Phase 20h slice I: validate the rollout percentage is in
        // [0.0, 100.0] and both idents are Models.
        if let Some(spec) = &p.rollout {
            if !(0.0..=100.0).contains(&spec.variant_percent) {
                self.errors.push(TypeError::new(
                    TypeErrorKind::RolloutPercentOutOfRange {
                        prompt: p.name.name.clone(),
                        got: spec.variant_percent,
                    },
                    spec.span,
                ));
            }
            for ident in [&spec.variant, &spec.baseline] {
                if let Some(Binding::Decl(def_id)) = self.bindings.get(&ident.span) {
                    let def_id = *def_id;
                    let entry = self.symbols.get(def_id);
                    if !self.entry_kind_is_model(entry.kind, &ident.name) {
                        let got = format!("{:?}", entry.kind).to_lowercase();
                        self.errors.push(TypeError::new(
                            TypeErrorKind::RouteTargetNotModel {
                                prompt: p.name.name.clone(),
                                target: ident.name.clone(),
                                got_kind: got,
                            },
                            ident.span,
                        ));
                    } else {
                        self.check_model_output_format(p, def_id, ident);
                    }
                }
            }
        }

        // Phase 20h slice F: every ensemble model must resolve to a
        // `Decl::Model`. Duplicate model names in the list are flagged
        // as `EnsembleDuplicateModel` — a vote where two slots are the
        // same provider-model pair degenerates to voting only twice,
        // which is almost always unintended.
        if let Some(spec) = &p.ensemble {
            let mut seen = std::collections::BTreeSet::new();
            for model in &spec.models {
                if !seen.insert(model.name.clone()) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::EnsembleDuplicateModel {
                            prompt: p.name.name.clone(),
                            model: model.name.clone(),
                        },
                        model.span,
                    ));
                }
                if let Some(Binding::Decl(def_id)) = self.bindings.get(&model.span) {
                    let def_id = *def_id;
                    let entry = self.symbols.get(def_id);
                    if !self.entry_kind_is_model(entry.kind, &model.name) {
                        let got = format!("{:?}", entry.kind).to_lowercase();
                        self.errors.push(TypeError::new(
                            TypeErrorKind::RouteTargetNotModel {
                                prompt: p.name.name.clone(),
                                target: model.name.clone(),
                                got_kind: got,
                            },
                            model.span,
                        ));
                    } else {
                        self.check_model_output_format(p, def_id, model);
                    }
                }
            }
            if let Some(model) = &spec.disagreement_escalation {
                if let Some(Binding::Decl(def_id)) = self.bindings.get(&model.span) {
                    let def_id = *def_id;
                    let entry = self.symbols.get(def_id);
                    if !self.entry_kind_is_model(entry.kind, &model.name) {
                        let got = format!("{:?}", entry.kind).to_lowercase();
                        self.errors.push(TypeError::new(
                            TypeErrorKind::RouteTargetNotModel {
                                prompt: p.name.name.clone(),
                                target: model.name.clone(),
                                got_kind: got,
                            },
                            model.span,
                        ));
                    } else {
                        self.check_model_output_format(p, def_id, model);
                    }
                }
            }
        }

        // Phase 20h slice G (compiler follow-up): each adversarial
        // stage must resolve to a `DeclKind::Prompt`. The runtime
        // chains stage outputs as positional arguments to the next
        // stage, so stages must be function-like — prompts qualify,
        // bare models do not.
        //
        // Validation contract:
        //   propose:    arity + param types match the outer prompt;
        //               return type T1 is unconstrained.
        //   challenge:  arity = 1, param[0] accepts T1;
        //               return type T2 is unconstrained.
        //   adjudicate: arity = 2, param[0] accepts T1, param[1]
        //               accepts T2; return type must match the
        //               outer prompt's return type AND be a struct
        //               with a `contradiction: Bool` field.
        //
        // The `contradiction: Bool` contract makes
        // `TraceEvent::AdversarialContradiction` reachable — the
        // runtime reads this field to decide whether to emit it.
        if let Some(spec) = &p.adversarial {
            // Resolve each stage to a prompt decl. Stages that are
            // not prompts produce their own diagnostic and are
            // skipped for downstream arity / type checks.
            let stages: [(&'static str, &Ident); 3] = [
                ("propose", &spec.proposer),
                ("challenge", &spec.challenger),
                ("adjudicate", &spec.adjudicator),
            ];
            let mut prompt_refs: [Option<&'a PromptDecl>; 3] = [None, None, None];
            for (idx, (role, ident)) in stages.iter().enumerate() {
                if let Some(Binding::Decl(def_id)) = self.bindings.get(&ident.span) {
                    let def_id = *def_id;
                    let kind = self.symbols.get(def_id).kind;
                    if kind == corvid_resolve::DeclKind::Prompt {
                        prompt_refs[idx] = self.prompts_by_id.get(&def_id).copied();
                    } else {
                        let got = format!("{kind:?}").to_lowercase();
                        self.errors.push(TypeError::new(
                            TypeErrorKind::AdversarialStageNotPrompt {
                                prompt: p.name.name.clone(),
                                stage: (*role).into(),
                                target: ident.name.clone(),
                                got_kind: got,
                            },
                            ident.span,
                        ));
                    }
                }
            }

            // Only run arity / type chaining when every stage
            // resolved to a prompt — otherwise errors cascade on
            // unresolved stage shapes.
            if let [Some(proposer), Some(challenger), Some(adjudicator)] = prompt_refs {
                let outer_params: Vec<Type> = p
                    .params
                    .iter()
                    .map(|param| self.type_ref_to_type(&param.ty))
                    .collect();
                let outer_ret = self.type_ref_to_type(&p.return_ty);

                // ---- propose: arity + params match outer prompt --
                let prop_params: Vec<Type> = proposer
                    .params
                    .iter()
                    .map(|param| self.type_ref_to_type(&param.ty))
                    .collect();
                if prop_params.len() != outer_params.len() {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::AdversarialStageArity {
                            prompt: p.name.name.clone(),
                            stage: "propose".into(),
                            target: spec.proposer.name.clone(),
                            expected: outer_params.len(),
                            got: prop_params.len(),
                        },
                        spec.proposer.span,
                    ));
                } else {
                    for (i, (outer, got)) in outer_params.iter().zip(prop_params.iter()).enumerate()
                    {
                        if !outer.is_assignable_to(got)
                            && !matches!(outer, Type::Unknown)
                            && !matches!(got, Type::Unknown)
                        {
                            self.errors.push(TypeError::new(
                                TypeErrorKind::AdversarialStageParamType {
                                    prompt: p.name.name.clone(),
                                    stage: "propose".into(),
                                    target: spec.proposer.name.clone(),
                                    index: i,
                                    expected: self.type_name(&outer),
                                    got: self.type_name(&got),
                                },
                                spec.proposer.span,
                            ));
                        }
                    }
                }
                let prop_ret = self.type_ref_to_type(&proposer.return_ty);

                // ---- challenge: arity = 1, accepts prop_ret ------
                let chal_params: Vec<Type> = challenger
                    .params
                    .iter()
                    .map(|param| self.type_ref_to_type(&param.ty))
                    .collect();
                if chal_params.len() != 1 {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::AdversarialStageArity {
                            prompt: p.name.name.clone(),
                            stage: "challenge".into(),
                            target: spec.challenger.name.clone(),
                            expected: 1,
                            got: chal_params.len(),
                        },
                        spec.challenger.span,
                    ));
                } else if !prop_ret.is_assignable_to(&chal_params[0])
                    && !matches!(prop_ret, Type::Unknown)
                    && !matches!(chal_params[0], Type::Unknown)
                {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::AdversarialStageParamType {
                            prompt: p.name.name.clone(),
                            stage: "challenge".into(),
                            target: spec.challenger.name.clone(),
                            index: 0,
                            expected: self.type_name(&prop_ret),
                            got: self.type_name(&chal_params[0]),
                        },
                        spec.challenger.span,
                    ));
                }
                let chal_ret = self.type_ref_to_type(&challenger.return_ty);

                // ---- adjudicate: arity = 2, accepts (prop_ret, chal_ret) --
                let adj_params: Vec<Type> = adjudicator
                    .params
                    .iter()
                    .map(|param| self.type_ref_to_type(&param.ty))
                    .collect();
                if adj_params.len() != 2 {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::AdversarialStageArity {
                            prompt: p.name.name.clone(),
                            stage: "adjudicate".into(),
                            target: spec.adjudicator.name.clone(),
                            expected: 2,
                            got: adj_params.len(),
                        },
                        spec.adjudicator.span,
                    ));
                } else {
                    if !prop_ret.is_assignable_to(&adj_params[0])
                        && !matches!(prop_ret, Type::Unknown)
                        && !matches!(adj_params[0], Type::Unknown)
                    {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::AdversarialStageParamType {
                                prompt: p.name.name.clone(),
                                stage: "adjudicate".into(),
                                target: spec.adjudicator.name.clone(),
                                index: 0,
                                expected: self.type_name(&prop_ret),
                                got: self.type_name(&adj_params[0]),
                            },
                            spec.adjudicator.span,
                        ));
                    }
                    if !chal_ret.is_assignable_to(&adj_params[1])
                        && !matches!(chal_ret, Type::Unknown)
                        && !matches!(adj_params[1], Type::Unknown)
                    {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::AdversarialStageParamType {
                                prompt: p.name.name.clone(),
                                stage: "adjudicate".into(),
                                target: spec.adjudicator.name.clone(),
                                index: 1,
                                expected: self.type_name(&chal_ret),
                                got: self.type_name(&adj_params[1]),
                            },
                            spec.adjudicator.span,
                        ));
                    }
                }
                let adj_ret = self.type_ref_to_type(&adjudicator.return_ty);

                // ---- adjudicator return = outer return -----------
                if !adj_ret.is_assignable_to(&outer_ret)
                    && !matches!(adj_ret, Type::Unknown)
                    && !matches!(outer_ret, Type::Unknown)
                {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::AdversarialStageReturnType {
                            prompt: p.name.name.clone(),
                            stage: "adjudicate".into(),
                            target: spec.adjudicator.name.clone(),
                            expected: self.type_name(&outer_ret),
                            got: self.type_name(&adj_ret),
                        },
                        spec.adjudicator.span,
                    ));
                }

                // ---- adjudicator return carries `contradiction: Bool` --
                // Clone out the matching field's TypeRef first so
                // we can release the `types_by_id` borrow before
                // calling `type_ref_to_type` (which needs &mut self).
                let contradiction_ok = match &adj_ret {
                    Type::Struct(def_id) => {
                        let field_types: Vec<TypeRef> = self
                            .types_by_id
                            .get(def_id)
                            .map(|td| {
                                td.fields
                                    .iter()
                                    .filter(|f| f.name.name == "contradiction")
                                    .map(|f| f.ty.clone())
                                    .collect()
                            })
                            .unwrap_or_default();
                        field_types
                            .iter()
                            .any(|tr| matches!(self.type_ref_to_type(tr), Type::Bool))
                    }
                    Type::Unknown => true,
                    _ => false,
                };
                if !contradiction_ok {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::AdversarialAdjudicatorMissingContradictionField {
                            prompt: p.name.name.clone(),
                            target: spec.adjudicator.name.clone(),
                            got: self.type_name(&adj_ret),
                        },
                        spec.adjudicator.span,
                    ));
                }
            }
        }
    }

    fn check_model_output_format(
        &mut self,
        prompt: &PromptDecl,
        model_def_id: corvid_resolve::DefId,
        model_ident: &Ident,
    ) {
        if let Some(crate::LoadedModel::Language(_)) = self.models.and_then(|models| models.get(&model_ident.name)) {
            self.check_local_language_prompt(prompt, model_ident);
        }
        let Some(required) = prompt.output_format_required.as_ref() else {
            return;
        };
        let got = self.model_output_format(model_def_id);
        if got.as_deref() != Some(required.name.as_str()) {
            self.errors.push(TypeError::new(
                TypeErrorKind::ModelOutputFormatMismatch {
                    prompt: prompt.name.name.clone(),
                    model: model_ident.name.clone(),
                    required: required.name.clone(),
                    got,
                },
                model_ident.span,
            ));
        }
    }


    /// A model's answer is read as public JSON into the prompt's result, so
    /// the result must be a type JSON can be read into: the same rule
    /// `T.from_json` follows. A stream's items, a partial record, and a
    /// result that is `Grounded` or `Tainted` as a whole are read as their
    /// inner type, and a `Grounded` inside the answer, as in
    /// `List<Grounded<String>>`, as its value: the interpreter grounds each
    /// such item with the prompt's sources (provenance through collections
    /// P3). `Ranked` is refused on its own by `E0252`.
    fn check_prompt_answer_readable(&mut self, p: &PromptDecl, return_ty: &Type) {
        let mut answer = return_ty;
        while let Type::Stream(inner) | Type::Partial(inner) | Type::Grounded(inner) | Type::Tainted(inner) = answer {
            answer = inner;
        }
        if answer.mentions(&|ty| matches!(ty, Type::Ranked(_))) {
            return;
        }
        let mut plain = answer.clone();
        plain.replace_within(&mut |ty| match ty {
            Type::Grounded(inner) => {
                *ty = (**inner).clone();
                false
            }
            _ => false,
        });
        let answer = &plain;
        if let Some(reason) = self.json_wire_problem(answer, false) {
            self.errors.push(TypeError::new(
                TypeErrorKind::PromptResultUnreadable { prompt: p.name.name.clone(), result: self.type_name(answer), reason },
                p.return_ty.span(),
            ));
        }
    }

    /// `with batch` sends one whole request to a provider's batch API and
    /// takes its answer hours later, so the prompt must be one call that
    /// answers whole. A prompt that calls functions would need a batch per
    /// turn, and is refused until that is built (batch requests BR-3).
    fn check_batch(&mut self, p: &PromptDecl, return_ty: &Type, span: corvid_ast::Span) {
        let reason = if matches!(return_ty, Type::Stream(_)) {
            Some("it streams its answer, and a batch answers whole, hours later".to_string())
        } else if p.params.iter().any(|param| matches!(param.ty, TypeRef::Function { .. })) {
            Some("it calls functions, and each function turn would be another batch; a batch prompt that calls functions is not supported yet".to_string())
        } else if p.progressive.is_some() {
            Some("`progressive` asks one model after another, each waiting on the last".to_string())
        } else if p.ensemble.is_some() {
            Some("`ensemble` asks several models for one answer".to_string())
        } else if p.adversarial.is_some() {
            Some("`adversarial` asks three models in turn".to_string())
        } else {
            None
        };
        if let Some(reason) = reason {
            self.errors.push(TypeError::new(TypeErrorKind::BatchPromptUnusable { prompt: p.name.name.clone(), reason }, span));
        }
    }

    /// `with provider_cache` needs fixed text for the provider to cache:
    /// the prompt's system messages, or its template's text before the
    /// first placeholder, as the runtime's cache point reads them.
    fn check_provider_cache(&mut self, p: &PromptDecl, span: corvid_ast::Span) {
        let has_system = p.messages.iter().any(|message| message.role == "system");
        let has_prefix = p.messages.is_empty() && corvid_ast::prompt_template::fixed_prefix_len(&p.template, &param_names(p)) > 0;
        if !has_system && !has_prefix {
            let reason = if p.messages.is_empty() {
                "its template begins with a placeholder, so no text is the same on every call".to_string()
            } else {
                "it has no `system:` message, and its other messages are not cached".to_string()
            };
            self.errors.push(TypeError::new(TypeErrorKind::ProviderCacheUnusable { prompt: p.name.name.clone(), reason }, span));
        }
    }

    /// A prompt routed to an imported GGUF model (Native model inference
    /// N3). It answers text, a typed value through generation constrained
    /// to the declared type, or a stream of either. Whether the type's schema
    /// can be enforced, and whether the template's own words and the schema
    /// fit the model's context, are checked by the driver after lowering,
    /// where the schema is built (`LocalPrompt`).
    fn check_local_language_prompt(&mut self, prompt: &PromptDecl, model: &Ident) {
        if let Some(span) = prompt.stream.batch {
            self.errors.push(TypeError::new(
                TypeErrorKind::BatchPromptUnusable {
                    prompt: prompt.name.name.clone(),
                    reason: format!("it is routed to the local model `{}`, which runs in this process and has no batch API", model.name),
                },
                span,
            ));
        }
        if let Some(span) = prompt.stream.provider_cache {
            self.errors.push(TypeError::new(
                TypeErrorKind::ProviderCacheUnusable {
                    prompt: prompt.name.name.clone(),
                    reason: format!("it is routed to the local model `{}`, which runs in this process and has no provider cache", model.name),
                },
                span,
            ));
        }
        let names = param_names(prompt);
        let fixed_words: String = if prompt.messages.is_empty() {
            corvid_ast::prompt_template::fixed_text(&prompt.template, &names)
        } else {
            prompt
                .messages
                .iter()
                .map(|message| corvid_ast::prompt_template::fixed_text(&message.template, &names))
                .collect::<Vec<_>>()
                .join("\n")
        };
        self.local_prompts.push(crate::LocalPrompt {
            prompt: prompt.name.name.clone(),
            model: model.name.clone(),
            span: model.span,
            fixed_words,
        });
    }

    /// A model reference is valid when it names a LOCAL `model`
    /// declaration or a use-import whose target is a model
    /// (slice 45o). Field-level validation (`output_format`,
    /// capability tiers) runs where the model is DECLARED; the
    /// importing file trusts the defining module's check.
    fn entry_kind_is_model(&self, kind: corvid_resolve::DeclKind, name: &str) -> bool {
        match kind {
            corvid_resolve::DeclKind::Model => true,
            // A GGUF language model the program imports (B51 N3).
            corvid_resolve::DeclKind::Import => {
                matches!(self.models.and_then(|models| models.get(name)), Some(crate::LoadedModel::Language(_)))
            }
            corvid_resolve::DeclKind::ImportedUse => self
                .module_resolution
                .and_then(|m| m.lookup_imported_use(name))
                .map(|t| t.export.kind == corvid_resolve::DeclKind::Model)
                .unwrap_or(false),
            _ => false,
        }
    }

    /// Conversation history rules (slice 46c): at most one
    /// `List<AiMessage>` parameter; it must not be interpolated in
    /// any template (it splices structurally); a LOCAL AiMessage
    /// declaration must carry the `role`/`content` String shape.
    pub(super) fn check_prompt_history(&mut self, p: &corvid_ast::PromptDecl) {
        let is_history = |param: &corvid_ast::Param| {
            matches!(&param.ty, corvid_ast::TypeRef::Generic { name, args, .. }
                if name.name == "List"
                    && args.len() == 1
                    && matches!(&args[0], corvid_ast::TypeRef::Named { name, .. } if name.name == "AiMessage"))
        };
        let history: Vec<&corvid_ast::Param> =
            p.params.iter().filter(|param| is_history(param)).collect();
        if history.len() > 1 {
            self.errors.push(TypeError::new(
                TypeErrorKind::PromptHistoryInvalid {
                    prompt: p.name.name.clone(),
                    message: "a prompt may declare at most one `List<AiMessage>` history parameter"
                        .into(),
                },
                history[1].span,
            ));
        }
        let Some(history) = history.first() else {
            return;
        };
        // Local AiMessage declarations must carry the canonical
        // shape (imported std/ai already does).
        if let Some(def_id) = self.symbols.lookup_def("AiMessage") {
            if let Some(decl) = self.types_by_id.get(&def_id) {
                let shape_ok = decl.fields.len() == 2
                    && decl
                        .fields
                        .iter()
                        .all(|f| f.name.name == "role" || f.name.name == "content");
                if !shape_ok {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::PromptHistoryInvalid {
                            prompt: p.name.name.clone(),
                            message:
                                "history requires AiMessage { role: String, content: String } — the local `AiMessage` declaration has a different shape"
                                    .into(),
                        },
                        history.span,
                    ));
                }
            }
        }
        // History splices structurally; `{history}` in a template is
        // almost always a bug.
        let needle = format!("{{{}}}", history.name.name);
        let names = param_names(p);
        let history_part = p
            .params
            .iter()
            .position(|param| std::ptr::eq(param, *history))
            .map(corvid_ast::prompt_template::TemplatePart::Param);
        let mut templates: Vec<&str> = vec![&p.template];
        templates.extend(p.messages.iter().map(|m| m.template.as_str()));
        let places_history = |template: &&str| {
            corvid_ast::prompt_template::template_parts(template, &names).into_iter().any(|part| Some(part) == history_part)
        };
        if templates.iter().any(places_history) {
            self.errors.push(TypeError::new(
                TypeErrorKind::PromptHistoryInvalid {
                    prompt: p.name.name.clone(),
                    message: format!(
                        "`{needle}` interpolates the history as JSON text — history splices structurally into the message array; remove the placeholder"
                    ),
                },
                history.span,
            ));
        }
    }

    fn model_output_format(&self, model_def_id: corvid_resolve::DefId) -> Option<String> {
        self.models_by_id.get(&model_def_id).and_then(|model| {
            model.fields.iter().find_map(|field| {
                if field.name.name != "output_format" {
                    return None;
                }
                match &field.value {
                    DimensionValue::Name(value) => Some(value.clone()),
                    _ => None,
                }
            })
        })
    }
}

/// The prompt's parameter names, in order, as
/// `corvid_ast::prompt_template` reads a template against them.
impl Checker<'_> {
    /// A brace that is a near miss of a parameter's name is a typo the
    /// model would be sent as text (prompt placeholder typos PT-1), in the
    /// single template and in every role block.
    fn check_placeholder_typos(&mut self, prompt: &PromptDecl) {
        let names = param_names(prompt);
        let templates: Vec<(&str, corvid_ast::Span)> = if prompt.messages.is_empty() {
            vec![(prompt.template.as_str(), prompt.template_span)]
        } else {
            prompt.messages.iter().map(|message| (message.template.as_str(), message.span)).collect()
        };
        for (template, span) in templates {
            for miss in corvid_ast::prompt_template::near_miss_placeholders(template, &names) {
                self.errors.push(TypeError::new(
                    TypeErrorKind::PromptPlaceholderTypo {
                        prompt: prompt.name.name.clone(),
                        written: miss.written,
                        param: names[miss.param].to_string(),
                    },
                    span,
                ));
            }
        }
    }
}

fn param_names(prompt: &PromptDecl) -> Vec<&str> {
    prompt.params.iter().map(|param| param.name.name.as_str()).collect()
}
