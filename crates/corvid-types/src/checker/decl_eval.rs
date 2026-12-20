use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Block, EvalAssert, EvalDecl, FixtureDecl, Ident, MockDecl, Span, TestDecl};

/// The signature a mock is checked against — tool or prompt.
struct MockTargetSig {
    params: Vec<corvid_ast::Param>,
    return_ty: corvid_ast::TypeRef,
}
use corvid_resolve::{Binding, DeclKind};

impl<'a> Checker<'a> {
    pub(super) fn check_eval(&mut self, e: &EvalDecl) {
        self.check_assertion_decl(&e.body, &e.assertions);
    }

    pub(super) fn check_test(&mut self, t: &TestDecl) {
        let prev = std::mem::replace(&mut self.in_test_body, true);
        if let Some(caller) = &t.caller {
            self.check_test_caller(caller);
        }
        let prev_caller = self.test_has_caller.replace(t.caller.is_some());
        self.check_assertion_decl(&t.body, &t.assertions);
        self.test_has_caller = prev_caller;
        self.in_test_body = prev;
    }

    pub(super) fn check_fixture(&mut self, f: &FixtureDecl) {
        self.bind_params(&f.params);
        let declared_ret = self.type_ref_to_type(&f.return_ty);
        let prev_ret = std::mem::replace(&mut self.current_return, Some(declared_ret));
        let prev_in_agent = std::mem::replace(&mut self.in_agent_body, false);
        self.untrusted_branch = None;
        let prev_in_test = std::mem::replace(&mut self.in_test_body, true);
        let prev_saw_stream_output = std::mem::replace(&mut self.saw_stream_output, false);
        self.check_block(&f.body);
        self.current_return = prev_ret;
        self.in_agent_body = prev_in_agent;
        self.in_test_body = prev_in_test;
        self.saw_stream_output = prev_saw_stream_output;
    }

    pub(super) fn check_mock(&mut self, m: &MockDecl) {
        // A mock replaces a TOOL or a PROMPT (slice 45q — prompt
        // targets used to be rejected with E0203, making prompt
        // mocks unusable).
        // The target's signature, and the module that declares it when it
        // was imported with `use`: its types are read there.
        let target = match self.bindings.get(&m.target.span).cloned() {
            Some(Binding::Decl(def_id)) => match self.symbols.get(def_id).kind {
                DeclKind::Tool => {
                    let tool = *self.tools_by_id.get(&def_id).expect("tool DefId not indexed");
                    Ok((MockTargetSig { params: tool.params.clone(), return_ty: tool.return_ty.clone() }, None))
                }
                DeclKind::Prompt => {
                    let prompt = *self.prompts_by_id.get(&def_id).expect("prompt DefId not indexed");
                    Ok((MockTargetSig { params: prompt.params.clone(), return_ty: prompt.return_ty.clone() }, None))
                }
                DeclKind::ImportedUse => self.imported_mock_target(m),
                kind => Err(Some(what_a_mock_cannot_replace(kind, false))),
            },
            Some(Binding::BuiltIn(_)) => Err(Some("it is built into Corvid".to_string())),
            Some(Binding::Local(_)) => Err(Some("it is a local name".to_string())),
            // The name is declared nowhere, and the resolver has said so.
            None => Err(None),
        };
        let target = match target {
            Ok(target) => Some(target),
            Err(what) => {
                if let Some(what) = what {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::NotAMockTarget { target: m.target.name.clone(), what },
                        m.target.span,
                    ));
                }
                None
            }
        };
        if let Some((tool, declared_in)) = target {
            if tool.params.len() != m.params.len() {
                self.errors.push(TypeError::new(
                    TypeErrorKind::ArityMismatch {
                        callee: format!("mock {}", m.target.name),
                        expected: tool.params.len(),
                        got: m.params.len(),
                    },
                    m.span,
                ));
            }
            for (tool_param, mock_param) in tool.params.iter().zip(&m.params) {
                let expected = self.field_type_in(&tool_param.ty, declared_in);
                let got = self.type_ref_to_type(&mock_param.ty);
                if expected != got {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeMismatch {
                            expected: self.type_name(&expected),
                            got: self.type_name(&got),
                            context: format!(
                                "mock `{}` parameter `{}`",
                                m.target.name, mock_param.name.name
                            ),
                        },
                        mock_param.span,
                    ));
                }
            }
            let expected = self.field_type_in(&tool.return_ty, declared_in);
            let got = self.type_ref_to_type(&m.return_ty);
            if expected != got {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: self.type_name(&expected),
                        got: self.type_name(&got),
                        context: format!("mock `{}` return type", m.target.name),
                    },
                    m.return_ty.span(),
                ));
            }
        }
        self.bind_params(&m.params);
        let declared_ret = self.type_ref_to_type(&m.return_ty);
        // A mock for a streaming prompt or tool yields its items, as a
        // streaming agent does.
        let yields = matches!(declared_ret, Type::Stream(_));
        let prev_ret = std::mem::replace(&mut self.current_return, Some(declared_ret));
        let prev_in_agent = std::mem::replace(&mut self.in_agent_body, yields);
        self.untrusted_branch = None;
        let prev_in_test = std::mem::replace(&mut self.in_test_body, true);
        let prev_saw_stream_output = std::mem::replace(&mut self.saw_stream_output, false);
        self.resolve_effect_row_in_mock(&m.effect_row);
        self.check_block(&m.body);
        self.current_return = prev_ret;
        self.in_agent_body = prev_in_agent;
        self.in_test_body = prev_in_test;
        self.saw_stream_output = prev_saw_stream_output;
    }

    /// A mock whose target is a tool or prompt imported with `use`: its
    /// signature, the module that declares it, and a record for lowering
    /// of which declaration the mock stands in for. A mock could once
    /// name only a declaration of its own file, so a test could not
    /// replace anything it imported.
    ///
    /// When the name is not one a mock can replace, what it is instead.
    /// `Err(None)` when the import itself failed, which is reported where
    /// it is written.
    fn imported_mock_target(&mut self, m: &MockDecl) -> Result<(MockTargetSig, Option<&'a corvid_resolve::ResolvedModule>), Option<String>> {
        let modules = self.module_resolution.ok_or(None)?;
        let used = modules.lookup_imported_use(&m.target.name).ok_or(None)?;
        let module = modules.lookup_by_path(&used.module_path).ok_or(None)?;
        let found = module.file.decls.iter().find_map(|decl| match decl {
            corvid_ast::Decl::Tool(tool) if tool.name.name == used.export.name => {
                Some((MockTargetSig { params: tool.params.clone(), return_ty: tool.return_ty.clone() }, super::ImportedCallKind::Tool))
            }
            corvid_ast::Decl::Prompt(prompt) if prompt.name.name == used.export.name => {
                Some((MockTargetSig { params: prompt.params.clone(), return_ty: prompt.return_ty.clone() }, super::ImportedCallKind::Prompt))
            }
            _ => None,
        });
        let Some((sig, kind)) = found else {
            return Err(Some(what_a_mock_cannot_replace(used.export.kind, true)));
        };
        self.imported_calls.insert(
            m.target.span,
            super::ImportedCallTarget {
                module_path: module.path.to_string_lossy().into_owned(),
                def_id: used.export.def_id,
                name: used.export.name.clone(),
                kind,
            },
        );
        Ok((sig, Some(module)))
    }

    fn resolve_effect_row_in_mock(&mut self, row: &corvid_ast::EffectRow) {
        for effect in &row.effects {
            if !matches!(self.bindings.get(&effect.name.span), Some(Binding::Decl(_))) {
                self.errors.push(TypeError::new(
                    TypeErrorKind::EvalUnknownTool {
                        name: effect.name.name.clone(),
                    },
                    effect.span,
                ));
            }
        }
    }

    fn check_assertion_decl(&mut self, body: &Block, assertions: &[EvalAssert]) {
        let prev_ret = self.current_return.take();
        let prev_in_agent = std::mem::replace(&mut self.in_agent_body, false);
        self.untrusted_branch = None;
        let prev_saw_stream_output = self.saw_stream_output;
        self.check_block(body);
        for assertion in assertions {
            self.check_eval_assert(assertion);
        }
        self.current_return = prev_ret;
        self.in_agent_body = prev_in_agent;
        self.saw_stream_output = prev_saw_stream_output;
    }

    fn check_eval_assert(&mut self, assertion: &EvalAssert) {
        match assertion {
            // Slice 46h: both compared values typecheck; the
            // comparison itself is over rendered text, so any type
            // is acceptable (structured values compare via their
            // JSON rendering).
            EvalAssert::Similar { expr, expected, .. } => {
                let _ = self.check_expr(expr);
                let _ = self.check_expr(expected);
            }
            EvalAssert::Judged { expr, .. } => {
                let _ = self.check_expr(expr);
            }
            EvalAssert::Value {
                expr,
                confidence,
                runs,
                span,
            } => {
                let ty = self.check_expr(expr);
                // D2: assert accepts `Grounded<Bool>` — same shape as
                // `if`-condition (consumes the bool to produce a
                // verdict, does not emit a laundered value).
                if !matches!(ty.ungrounded().certain(), Type::Bool | Type::Unknown) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::AssertNotBool {
                            got: self.type_name(&ty),
                        },
                        *span,
                    ));
                }
                if let Some(value) = confidence {
                    if !(0.0..=1.0).contains(value) {
                        self.errors.push(TypeError::with_guarantee(
                            TypeErrorKind::InvalidConfidence { value: *value },
                            *span,
                            "confidence.min_threshold",
                        ));
                    }
                }
                if matches!(runs, Some(0)) {
                    self.errors.push(TypeError::with_guarantee(
                        TypeErrorKind::InvalidConfidence { value: 0.0 },
                        *span,
                        "confidence.min_threshold",
                    ));
                }
            }
            EvalAssert::Snapshot { expr, .. } => {
                self.check_expr(expr);
            }
            EvalAssert::Called { tool, span } => {
                self.check_eval_callable(tool, *span);
            }
            EvalAssert::Approved { label, span } => {
                if !self.has_known_approval_label(&label.name) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::EvalUnknownApproval {
                            label: label.name.clone(),
                        },
                        *span,
                    ));
                }
            }
            EvalAssert::Refused { call, span, .. } => self.check_refused_assert(call, *span),
            // The call is checked as any expression, and the approval it
            // stops at must be one the program asks for, as for
            // `assert approved`.
            EvalAssert::StopsAt { call, label, span } => {
                self.check_expr(call);
                if !self.has_known_approval_label(&label.name) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::EvalUnknownApproval {
                            label: label.name.clone(),
                        },
                        *span,
                    ));
                }
            }
            EvalAssert::Cost { .. } => {}
            EvalAssert::Ordering {
                before,
                after,
                span,
            } => {
                self.check_eval_callable(before, *span);
                self.check_eval_callable(after, *span);
            }
        }
    }

    fn check_eval_callable(&mut self, ident: &Ident, span: Span) {
        match self.bindings.get(&ident.span) {
            Some(Binding::Decl(def_id)) => match self.symbols.get(*def_id).kind {
                DeclKind::Tool | DeclKind::Prompt | DeclKind::Agent => {}
                _ => {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::EvalUnknownTool {
                            name: ident.name.clone(),
                        },
                        span,
                    ));
                }
            },
            _ => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::EvalUnknownTool {
                        name: ident.name.clone(),
                    },
                    span,
                ));
            }
        }
    }
}

/// What a name a mock cannot replace is, for the message that refuses it:
/// "it is an agent, not a tool or a prompt". `imported` when it came in
/// with `use`.
fn what_a_mock_cannot_replace(kind: DeclKind, imported: bool) -> String {
    if kind == DeclKind::Import {
        return "it names a module imported whole, not a tool or a prompt in it".to_string();
    }
    let label = match kind {
        DeclKind::Fn => "function",
        kind => kind.label(),
    };
    let article = if label.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
    let from = if imported { " imported with `use`" } else { "" };
    let what = format!("it is {article} {label}{from}, not a tool or a prompt");
    match kind {
        DeclKind::Agent => format!("{what}; a test runs an agent as written, so mock the tools and prompts it calls"),
        DeclKind::Model => format!("{what}; mock the prompts that use it"),
        _ => what,
    }
}
