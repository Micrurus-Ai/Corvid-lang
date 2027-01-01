//! Top-level declaration parsing — the `parse_decl` dispatch and
//! every decl parser except `parse_prompt_decl` (which lives in
//! `parser/prompt.rs` alongside its dispatch-clause helpers).
//!
//! Covers: import, type + field, tool, effect, dimension, model
//! + model field + dimension value, agent, eval/test + assertion.
//!
//! Extracted from `parser.rs` as part of Phase 20i responsibility
//! decomposition.

use super::{describe_token, Parser};
use crate::errors::{ParseError, ParseErrorKind};
use crate::token::TokKind;
use corvid_ast::{
    ActionSpec, AgentDecl, Decl, DimensionValue, Effect,
    ExternAbi, OwnershipAnnotation, OwnershipMode,
    Ident,
    Param,
    StoreKind, ToolDecl,
    Visibility,
};

mod effect_dimension;
mod eval_test;
mod extend;
mod connector;
mod identity;
mod import;
mod model;
mod schedule;
mod server_route;
mod store;
mod table;
mod test_caller;
mod traces;
mod type_field;
mod local_type;

impl<'a> Parser<'a> {
    /// Whether the next tokens begin a declaration: exactly the cases
    /// [`Self::parse_decl`] dispatches on, contextual words included
    /// (`action name(`, `table`, `database`, `traces:`). The REPL asks
    /// this, so a declaration a file accepts is accepted there too; a
    /// separate keyword list had fallen behind (no `identity` or `action`).
    pub(super) fn at_decl_start(&self) -> bool {
        match self.peek() {
            TokKind::KwPublic
            | TokKind::KwImport
            | TokKind::KwType
            | TokKind::KwSession
            | TokKind::KwMemory
            | TokKind::KwTool
            | TokKind::KwPrompt
            | TokKind::KwServer
            | TokKind::KwIdentity
            | TokKind::KwConnector
            | TokKind::KwSchedule
            | TokKind::KwEval
            | TokKind::KwTest
            | TokKind::KwFixture
            | TokKind::KwMock
            | TokKind::KwAgent
            | TokKind::KwFn
            | TokKind::KwPub
            | TokKind::KwExtend
            | TokKind::KwEffect
            | TokKind::KwModel
            | TokKind::At => true,
            TokKind::Ident(word) if word == "browser" => {
                matches!(self.peek_ahead(1), TokKind::Ident(next) if matches!(next.as_str(), "callback" | "lifecycle"))
            }
            TokKind::Ident(word) if word == "component" || word == "local" || word == "choice" => true,
            TokKind::Ident(word) if word == "action" || word == "calc" => {
                matches!(self.peek_ahead(1), TokKind::Ident(_)) && matches!(self.peek_ahead(2), TokKind::LParen)
            }
            TokKind::Ident(_) => {
                self.at_contextual_block_decl("table") || self.at_contextual_block_decl("database") || self.at_traces_decl()
            }
            _ => false,
        }
    }

    pub(super) fn parse_decl(&mut self) -> Result<Decl, ParseError> {
        // Optional `public` / `public(package)` visibility prefix on
        // top-level type / tool / prompt / agent declarations. The
        // visibility modifier becomes load-bearing once cross-file
        // `.cor` imports land; on its own, it changes nothing about
        // existing single-file programs because same-file callers see
        // both `public` and private items regardless.
        let visibility = self.parse_optional_visibility()?;
        if !matches!(visibility, Visibility::Private) {
            match self.peek() {
                TokKind::KwType
                | TokKind::KwSession
                | TokKind::KwMemory
                | TokKind::KwTool
                | TokKind::KwPrompt
                | TokKind::KwServer
                | TokKind::KwAgent
                | TokKind::KwEffect
                | TokKind::KwModel
                | TokKind::KwFn
                | TokKind::At => {}
                TokKind::Ident(word) if word == "choice" || word == "local" || word == "action" || word == "calc" => {}
                TokKind::Ident(word) if word == "table" && self.at_contextual_block_decl("table") => {}
                TokKind::Ident(word) if word == "database" && self.at_contextual_block_decl("database") => {}
                other => {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: describe_token(other),
                            expected:
                                "`type`, `session`, `memory`, `tool`, `prompt`, `agent`, `calc`, or `@annotation` after `public`".into(),
                        },
                        span: self.peek_span(),
                    });
                }
            }
        }

        match self.peek() {
            TokKind::Ident(word) if word == "browser" && matches!(self.peek_ahead(1), TokKind::Ident(next) if matches!(next.as_str(), "callback" | "lifecycle")) => {
                self.parse_browser_callback()
            }
            TokKind::Ident(word) if word == "component" => self.parse_component_decl(),
            // `action name(` (B10): contextual, so `action` stays an
            // ordinary name everywhere else.
            TokKind::Ident(word)
                if word == "action"
                    && matches!(self.peek_ahead(1), TokKind::Ident(_))
                    && matches!(self.peek_ahead(2), TokKind::LParen) =>
            {
                self.parse_action_decl(visibility).map(Decl::Agent)
            }
            TokKind::Ident(_) if self.at_contextual_block_decl("table") => self.parse_table_decl(visibility).map(Decl::Table),
            TokKind::Ident(_) if self.at_contextual_block_decl("database") => self.parse_database_decl(visibility).map(Decl::Database),
            // `traces:` (lineage L3): contextual, so `traces` stays an
            // ordinary name everywhere else.
            TokKind::Ident(_) if self.at_traces_decl() => self.parse_traces_decl().map(Decl::Traces),
            TokKind::KwImport => self.parse_import_decl().map(Decl::Import),
            TokKind::Ident(word) if word == "local" => self.parse_local_type(visibility),
            TokKind::KwType => self.parse_type_decl(visibility, false).map(Decl::Type),
            TokKind::Ident(word) if word == "choice" => self.parse_type_decl(visibility, true).map(Decl::Type),
            TokKind::KwSession => self
                .parse_store_decl(StoreKind::Session, visibility)
                .map(Decl::Store),
            TokKind::KwMemory => self
                .parse_store_decl(StoreKind::Memory, visibility)
                .map(Decl::Store),
            TokKind::KwTool => self.parse_tool_decl(visibility).map(Decl::Tool),
            TokKind::KwPrompt => self.parse_prompt_decl(visibility).map(Decl::Prompt),
            TokKind::KwServer => self.parse_server_decl().map(Decl::Server),
            TokKind::KwIdentity => self.parse_identity_decl().map(Decl::Identity),
            TokKind::KwConnector => self.parse_connector_decl().map(Decl::Connector),
            TokKind::KwSchedule => self.parse_schedule_decl().map(Decl::Schedule),
            TokKind::KwEval => self.parse_eval_decl().map(Decl::Eval),
            TokKind::KwTest => self.parse_test_decl().map(Decl::Test),
            TokKind::KwFixture => self.parse_fixture_decl().map(Decl::Fixture),
            TokKind::KwMock => self.parse_mock_decl().map(Decl::Mock),
            TokKind::KwAgent => self.parse_agent_decl(visibility).map(Decl::Agent),
            TokKind::KwFn => self.parse_fn_decl(visibility).map(Decl::Fn),
            TokKind::KwPub => self.parse_extern_agent_decl().map(Decl::Agent),
            TokKind::KwExtend => self.parse_extend_decl().map(Decl::Extend),
            // `calc name(` (pure functions as a headline, Phase 1):
            // contextual, as `action` is, so a program that uses `calc`
            // as a name is unaffected.
            TokKind::Ident(word)
                if word == "calc"
                    && matches!(self.peek_ahead(1), TokKind::Ident(_))
                    && matches!(self.peek_ahead(2), TokKind::LParen) =>
            {
                self.parse_fn_decl(visibility).map(Decl::Fn)
            }
            TokKind::KwEffect => self.parse_effect_decl(visibility).map(Decl::Effect),
            TokKind::KwModel => self.parse_model_decl(visibility).map(Decl::Model),
            TokKind::At if matches!(self.peek_ahead(1), TokKind::Ident(w) if w == "json") => {
                let case = self.parse_type_json_case()?;
                // `@json(case: ...)` may come before or after `public`.
                let visibility = match visibility {
                    Visibility::Private => self.parse_optional_visibility()?,
                    declared => declared,
                };
                let choice = matches!(self.peek(), TokKind::Ident(w) if w == "choice");
                if !matches!(self.peek(), TokKind::KwType) && !choice {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: describe_token(self.peek()),
                            expected: "`type` after `@json(case: ...)`".into(),
                        },
                        span: self.peek_span(),
                    });
                }
                let mut decl = self.parse_type_decl(visibility, choice)?;
                decl.json_case = Some(case);
                Ok(Decl::Type(decl))
            }
            TokKind::At => {
                // Annotations, and for an action its `@approval(...)`
                // policy, in any order.
                let mut attributes = Vec::new();
                let mut constraints = Vec::new();
                let mut approval: Option<corvid_ast::ApprovalSpec> = None;
                let mut retired: Option<corvid_ast::Retirement> = None;
                while matches!(self.peek(), TokKind::At) {
                    if matches!(self.peek_ahead(1), TokKind::Ident(name) if name == "retired") {
                        if retired.is_some() {
                            return Err(ParseError {
                                kind: ParseErrorKind::UnexpectedToken { got: "a second `@retired`".into(), expected: "at most one `@retired(\"…\")`".into() },
                                span: self.peek_span(),
                            });
                        }
                        retired = Some(self.parse_retirement()?);
                        self.skip_newlines();
                    } else if matches!(self.peek_ahead(1), TokKind::Ident(name) if name == "approval") {
                        if approval.is_some() {
                            return Err(ParseError {
                                kind: ParseErrorKind::UnexpectedToken {
                                    got: "a second `@approval`".into(),
                                    expected: "at most one `@approval(...)`".into(),
                                },
                                span: self.peek_span(),
                            });
                        }
                        approval = Some(self.parse_approval_spec()?);
                        self.skip_newlines();
                    } else {
                        let (more_attributes, more_constraints) = self.parse_agent_annotations()?;
                        attributes.extend(more_attributes);
                        constraints.extend(more_constraints);
                    }
                }
                // `@retired("…")` may stand above `public tool …`, so the
                // visibility may follow the annotations.
                let visibility = if matches!(visibility, Visibility::Private) { self.parse_optional_visibility()? } else { visibility };
                // A tool or a prompt takes `@retired` alone (RD-1).
                if matches!(self.peek(), TokKind::KwTool | TokKind::KwPrompt) {
                    let annotated = !attributes.is_empty() || !constraints.is_empty() || approval.is_some();
                    if annotated || retired.is_none() {
                        return Err(ParseError {
                            kind: ParseErrorKind::UnexpectedToken {
                                got: describe_token(self.peek()),
                                expected: "only `@retired(\"…\")` before a `tool` or a `prompt`; the other annotations are an agent's".into(),
                            },
                            span: self.peek_span(),
                        });
                    }
                    if matches!(self.peek(), TokKind::KwTool) {
                        let mut tool = self.parse_tool_decl(visibility)?;
                        tool.retired = retired;
                        return Ok(Decl::Tool(tool));
                    }
                    let mut prompt = self.parse_prompt_decl(visibility)?;
                    prompt.retired = retired;
                    return Ok(Decl::Prompt(prompt));
                }
                if matches!(self.peek(), TokKind::Ident(word) if word == "action")
                    && matches!(self.peek_ahead(1), TokKind::Ident(_))
                    && matches!(self.peek_ahead(2), TokKind::LParen)
                {
                    let mut action = self.parse_action_decl(visibility)?;
                    action.constraints = constraints;
                    action.attributes = attributes;
                    action.retired = retired.clone();
                    if let Some(spec) = action.action.as_mut() {
                        spec.approval = approval;
                    }
                    return Ok(Decl::Agent(action));
                }
                if let Some(approval) = approval {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: "`@approval(...)` before an agent".into(),
                            expected: "`@approval(...)` before an `action` or a route; an agent's caller decides its approvals".into(),
                        },
                        span: approval.span,
                    });
                }
                let extern_abi = if matches!(self.peek(), TokKind::KwPub) {
                    let abi = self.parse_extern_abi_prefix()?;
                    self.skip_newlines();
                    Some(abi)
                } else {
                    None
                };
                if !matches!(self.peek(), TokKind::KwAgent) {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: describe_token(self.peek()),
                            expected: "`agent` after constraint annotations".into(),
                        },
                        span: self.peek_span(),
                    });
                }
                // `pub extern "c"` agents are implicitly Public
                // regardless of any preceding `public` keyword — FFI
                // export requires external visibility by definition.
                let effective_visibility = if extern_abi.is_some() {
                    Visibility::Public
                } else {
                    visibility
                };
                let mut agent = self.parse_agent_decl(effective_visibility)?;
                agent.extern_abi = extern_abi;
                agent.constraints = constraints;
                agent.attributes = attributes;
                agent.retired = retired;
                Ok(Decl::Agent(agent))
            }
            other => {
                if let Some((wrote, write)) = crate::another_language::declaration(other, self.peek_ahead(1)) {
                    return Err(crate::another_language::told(&wrote, write, self.peek_span()));
                }
                Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: describe_token(other),
                        expected: what_starts_a_declaration(other),
                    },
                    span: self.peek_span(),
                })
            }
        }
    }

}

/// What a line at the top of a file may start with, for the error at a word
/// that starts none. The words a program is most often made of come first.
/// A word another language starts a function with is told Corvid's two.
fn what_starts_a_declaration(found: &TokKind) -> String {
    let another_languages_function = matches!(found, TokKind::Ident(word) if matches!(word.as_str(), "def" | "function" | "func" | "fun"));
    if another_languages_function {
        return "a declaration. A function is written `calc` when it only computes, or `agent` when it does something".into();
    }
    // A word that does start one, with something else after it: the list
    // below holds the word itself, so it said `database` was found where
    // `database` was expected.
    if let TokKind::Ident(word) = found {
        let written = match word.as_str() {
            "database" => Some("`database library:`, with `engine:` and `location:` on lines of their own below it"),
            "table" => Some("`table Book:`, with a line for its `key` and one for each column below it"),
            "action" => Some("`action add_book(title: String) -> Book requires anyone:`, with its body below it"),
            "calc" => Some("`calc twice(n: Int) -> Int:`, with its body below it"),
            _ => None,
        };
        if let Some(written) = written {
            return format!("its whole first line, such as {written}");
        }
    }
    "a declaration, such as `agent`, `calc`, `action`, `prompt`, `tool`, `type`, `choice`, `table`, `database`, `identity`, `server`, `test` or `import`".into()
}

impl<'a> Parser<'a> {
    /// `@retired("why, and what to use instead")` and its line (RD-1). The
    /// reason is required: a retirement without one leaves the reader stuck.
    fn parse_retirement(&mut self) -> Result<corvid_ast::Retirement, ParseError> {
        let start = self.peek_span();
        self.bump(); // @
        self.bump(); // retired
        self.expect(TokKind::LParen, "`(` after `@retired`")?;
        let reason = match self.peek().clone() {
            TokKind::StringLit(reason) if !reason.trim().is_empty() => {
                self.bump();
                reason
            }
            other => {
                return Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: describe_token(&other),
                        expected: "the reason, as `@retired(\"use X instead\")`: why it is retired and what to use instead".into(),
                    },
                    span: self.peek_span(),
                })
            }
        };
        self.expect(TokKind::RParen, "`)` after the `@retired` reason")?;
        let span = start.merge(self.prev_span());
        self.expect_newline()?;
        Ok(corvid_ast::Retirement { reason, span })
    }

    // -- tool ----------------------------------------------------

    pub(super) fn parse_tool_decl(&mut self, visibility: Visibility) -> Result<ToolDecl, ParseError> {
        let start = self.peek_span();
        self.bump(); // tool

        let (name, name_span) = self.expect_ident()?;
        let params = self.parse_params()?;
        self.expect(TokKind::Arrow, "`->` before return type")?;
        let return_ty = self.parse_type_ref()?;
        let return_ownership = self.parse_optional_ownership_annotation()?;

        // Circuit breaker (slice 50k): contextual `breaker N` —
        // `breaker` stays an ordinary identifier everywhere else.
        let breaker = if matches!(self.peek(), TokKind::Ident(w) if w == "breaker") {
            self.bump();
            Some(self.parse_u64_literal("breaker failure threshold")?)
        } else {
            None
        };

        let effect = if matches!(self.peek(), TokKind::KwDangerous) {
            self.bump();
            Effect::Dangerous
        } else {
            Effect::Safe
        };

        let effect_row = self.parse_uses_clause()?;

        let end = self.peek_span();
        if matches!(self.peek(), TokKind::Colon) {
            return Err(crate::another_language::told("a body for a `tool`", "a `tool` names what another program does for this one. What this program does itself is an `agent`, or a `calc` when it only computes", end));
        }
        self.expect_newline()?;
        Ok(ToolDecl {
            name: Ident::new(name, name_span),
            retired: None,
            params,
            return_ty,
            return_ownership,
            breaker,
            effect,
            effect_row,
            visibility,
            span: start.merge(end),
        })
    }

    pub(super) fn parse_dimension_value(&mut self) -> Result<DimensionValue, ParseError> {
        let span = self.peek_span();
        match self.peek().clone() {
            TokKind::KwTrue => {
                self.bump();
                Ok(DimensionValue::Bool(true))
            }
            TokKind::KwFalse => {
                self.bump();
                Ok(DimensionValue::Bool(false))
            }
            // The one cost literal reader, from the written digits.
            TokKind::Dollar => self.parse_cost_literal().map(DimensionValue::Cost),
            TokKind::Int(n) => {
                self.bump();
                Ok(DimensionValue::Number(
                    self.consume_optional_duration_suffix(n as f64),
                ))
            }
            TokKind::Float { value: n, .. } => {
                self.bump();
                Ok(DimensionValue::Number(self.consume_optional_duration_suffix(n)))
            }
            TokKind::StringLit(s) => {
                self.bump();
                Ok(DimensionValue::Name(s))
            }
            TokKind::Ident(name) => {
                self.bump();
                if name == "streaming" && matches!(self.peek(), TokKind::LParen) {
                    self.bump(); // (
                    self.expect_contextual_ident("backpressure")?;
                    self.expect(TokKind::Colon, "`:` after `backpressure`")?;
                    let backpressure = self.parse_backpressure_policy()?;
                    self.expect(TokKind::RParen, "`)` after streaming latency config")?;
                    return Ok(DimensionValue::Streaming { backpressure });
                }
                // Check for confidence-gated trust: `autonomous_if_confident(0.95)`
                if name.ends_with("_if_confident") && matches!(self.peek(), TokKind::LParen) {
                    self.bump(); // (
                    let threshold = match self.peek().clone() {
                        TokKind::Float { value: f, .. } => { self.bump(); f }
                        TokKind::Int(n) => { self.bump(); n as f64 }
                        other => {
                            return Err(ParseError {
                                kind: ParseErrorKind::UnexpectedToken {
                                    got: describe_token(&other),
                                    expected: "a confidence threshold (0.0–1.0)".into(),
                                },
                                span: self.peek_span(),
                            });
                        }
                    };
                    self.expect(TokKind::RParen, "`)` after confidence threshold")?;
                    let above = name.strip_suffix("_if_confident").unwrap_or(&name).to_string();
                    Ok(DimensionValue::ConfidenceGated {
                        threshold,
                        above,
                        below: "human_required".to_string(),
                    })
                } else {
                    Ok(DimensionValue::Name(name))
                }
            }
            other => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(&other),
                    expected: "a dimension value".into(),
                },
                span,
            }),
        }
    }

    // -- prompt --------------------------------------------------

    // -- agent ---------------------------------------------------

    fn parse_extern_agent_decl(&mut self) -> Result<AgentDecl, ParseError> {
        let extern_abi = self.parse_extern_abi_prefix()?;
        self.skip_newlines();
        if !matches!(self.peek(), TokKind::KwAgent) {
            return Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(self.peek()),
                    expected: "`agent` after `pub extern \"c\"`".into(),
                },
                span: self.peek_span(),
            });
        }
        // `pub extern "c" agent ...` is implicitly Public — FFI
        // export means the agent is by definition visible to
        // external callers.
        let mut agent = self.parse_agent_decl(Visibility::Public)?;
        agent.extern_abi = Some(extern_abi);
        Ok(agent)
    }

    fn parse_extern_abi_prefix(&mut self) -> Result<ExternAbi, ParseError> {
        self.expect(TokKind::KwPub, "`pub` before `extern`")?;
        self.expect(TokKind::KwExtern, "`extern` after `pub`")?;
        let span = self.peek_span();
        let abi = match self.peek().clone() {
            TokKind::StringLit(name) => {
                self.bump();
                name
            }
            other => {
                return Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: describe_token(&other),
                        expected: "an ABI string literal like `\"c\"`".into(),
                    },
                    span,
                })
            }
        };
        match abi.to_ascii_lowercase().as_str() {
            "c" => Ok(ExternAbi::C),
            _ => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: format!("ABI string `{abi}`"),
                    expected: "`\"c\"`".into(),
                },
                span,
            }),
        }
    }

    pub(super) fn parse_agent_decl(&mut self, visibility: Visibility) -> Result<AgentDecl, ParseError> {
        let start = self.peek_span();
        self.bump(); // agent

        let (name, name_span) = self.expect_ident()?;
        let params = self.parse_params()?;
        self.expect(TokKind::Arrow, "`->` before return type")?;
        let return_ty = self.parse_type_ref()?;
        let return_ownership = self.parse_optional_ownership_annotation()?;
        let effect_row = self.parse_uses_clause()?;
        self.expect(TokKind::Colon, "`:` after agent signature")?;
        self.expect_newline()?;

        let helpers_before = self.generated.len();
        let mut body = self.parse_indented_block()?;
        let return_ty = if self.generated.len() != helpers_before {
            super::authoring::ask_return_type(return_ty, &mut body)
        } else {
            return_ty
        };
        let end = body.span;

        Ok(AgentDecl {
            name: Ident::new(name, name_span),
            retired: None,
            extern_abi: None,
            params,
            return_ty,
            return_ownership,
            body,
            effect_row,
            constraints: Vec::new(),
            attributes: Vec::new(),
            visibility,
            action: None,
            span: start.merge(end),
        })
    }

    /// `action name(params) -> T [uses ...] requires <who>:` (B10): an
    /// agent with a declared caller policy. `requires` is required, so an
    /// action meant for everyone says `requires anyone`.
    pub(super) fn parse_action_decl(&mut self, visibility: Visibility) -> Result<AgentDecl, ParseError> {
        let start = self.peek_span();
        self.bump(); // action
        let (name, name_span) = self.expect_ident()?;
        let params = self.parse_params()?;
        self.expect(TokKind::Arrow, "`->` before the action's result type")?;
        let return_ty = self.parse_type_ref()?;
        let effect_row = self.parse_uses_clause()?;
        let Some(policy) = self.parse_route_policy()? else {
            return Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(self.peek()),
                    expected: "`requires` naming who may call the action: `requires anyone`, `requires authenticated`, `requires role(\"...\")` or `requires permission(\"...\")`".into(),
                },
                span: self.peek_span(),
            });
        };
        self.expect(TokKind::Colon, "`:` after the action's signature")?;
        self.expect_newline()?;
        // `assistants:`, `runs at once:` and `timeout:` are recognized only
        // among an action's first lines, in any order and each once, so the
        // words stay ordinary names everywhere else.
        let header_line = |parser: &Self, offset: usize| match parser.peek_ahead(offset) {
            TokKind::Ident(word) if word == "assistants" => matches!(parser.peek_ahead(offset + 1), TokKind::Colon),
            TokKind::Ident(word) if word == "timeout" => parser.request_timeout_line(offset),
            TokKind::Ident(word) if word == "runs" => {
                matches!(parser.peek_ahead(offset + 1), TokKind::Ident(at) if at == "at")
                    && matches!(parser.peek_ahead(offset + 2), TokKind::Ident(once) if once == "once")
            }
            _ => false,
        };
        let (assistants, runs_at_once, timeout, body) = if matches!(self.peek(), TokKind::Indent) && header_line(self, 1) {
            let block_start = self.peek_span();
            self.bump(); // Indent
            let mut assistants = None;
            let mut runs_at_once: Option<corvid_ast::RunsAtOnce> = None;
            let mut timeout: Option<corvid_ast::RequestTimeout> = None;
            while header_line(self, 0) {
                let line_span = self.peek_span();
                let twice = |what: &str| ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: format!("a second `{what}` line"),
                        expected: format!("one `{what}` line for the action"),
                    },
                    span: line_span,
                };
                if matches!(self.peek(), TokKind::Ident(word) if word == "assistants") {
                    if assistants.is_some() {
                        return Err(twice("assistants:"));
                    }
                    assistants = Some(self.parse_assistant_exposure()?);
                } else if matches!(self.peek(), TokKind::Ident(word) if word == "timeout") {
                    if timeout.is_some() {
                        return Err(twice("timeout:"));
                    }
                    timeout = Some(self.parse_request_timeout()?);
                } else {
                    if runs_at_once.is_some() {
                        return Err(twice("runs at once:"));
                    }
                    runs_at_once = Some(self.parse_runs_at_once()?);
                }
            }
            (assistants, runs_at_once, timeout, self.parse_block_after_indent(block_start)?)
        } else {
            (None, None, None, self.parse_indented_block()?)
        };
        let end = body.span;
        let spec = ActionSpec { policy, approval: None, assistants, runs_at_once, timeout, span: start.merge(name_span) };
        Ok(AgentDecl {
            name: Ident::new(name, name_span),
            retired: None,
            extern_abi: None,
            params,
            return_ty,
            return_ownership: None,
            body,
            effect_row,
            constraints: Vec::new(),
            attributes: Vec::new(),
            visibility,
            action: Some(spec),
            span: start.merge(end),
        })
    }

    /// `assistants: confirm "description"`: an authorized assistant may
    /// call the action, and the person it acts for confirms each call.
    /// `assistants: allow "description"` (B11): the assistant may run it
    /// without asking each time, inside the person's session or through a
    /// grant that names it with `allow`. An action people alone call
    /// leaves the line out, so there is no `never`.
    fn parse_assistant_exposure(&mut self) -> Result<corvid_ast::AssistantExposure, ParseError> {
        let start = self.peek_span();
        self.bump(); // assistants
        self.expect(TokKind::Colon, "`:` after `assistants`")?;
        let refused = |got: String, expected: &str, span| ParseError {
            kind: ParseErrorKind::UnexpectedToken { got, expected: expected.into() },
            span,
        };
        let mode_span = self.peek_span();
        let mode = match self.peek().clone() {
            TokKind::Ident(mode) if mode == "confirm" => {
                self.bump();
                corvid_ast::AssistantMode::Confirm
            }
            TokKind::Ident(mode) if mode == "allow" => {
                self.bump();
                corvid_ast::AssistantMode::Allow
            }
            TokKind::Ident(mode) if mode == "never" => {
                return Err(refused(
                    "`assistants: never`".into(),
                    "no `assistants:` line; an action without one is never offered to an assistant",
                    mode_span,
                ));
            }
            other => {
                return Err(refused(describe_token(&other), "`confirm` or `allow`", mode_span));
            }
        };
        let description = match self.peek().clone() {
            TokKind::StringLit(text) if !text.trim().is_empty() => {
                self.bump();
                text
            }
            other => {
                return Err(refused(
                    describe_token(&other),
                    "a description an assistant reads to decide whether to call this action, as in `confirm \"Move a card to another column.\"`",
                    self.peek_span(),
                ));
            }
        };
        let span = start.merge(self.prev_span());
        self.expect_newline()?;
        Ok(corvid_ast::AssistantExposure { mode, description, span })
    }

    /// `fn name(params) -> Ty:` — pure function declaration
    /// (slice 45r). Same signature surface as an agent minus the
    /// effect row, annotations, and extern ABI: a `fn` is
    /// statically effect-free, so none of those apply.
    pub(super) fn parse_fn_decl(
        &mut self,
        visibility: corvid_ast::Visibility,
    ) -> Result<corvid_ast::FnDecl, ParseError> {
        let start = self.peek_span();
        // `fn` is the spelling before `calc`, accepted with a warning
        // that points here, for the period `docs/stability.md` gives.
        let deprecated_fn = matches!(self.peek(), TokKind::KwFn).then_some(start);
        self.bump(); // calc, or fn
        let (name, name_span) = self.expect_ident()?;
        let params = self.parse_params()?;
        self.expect(TokKind::Arrow, "`->` before the calc's return type")?;
        let return_ty = self.parse_type_ref()?;
        self.expect(TokKind::Colon, "`:` after the calc's signature")?;
        self.expect_newline()?;
        let body = self.parse_indented_block()?;
        let span = start.merge(body.span);
        Ok(corvid_ast::FnDecl {
            name: corvid_ast::Ident::new(name, name_span),
            params,
            return_ty,
            body,
            visibility,
            deprecated_fn,
            span,
        })
    }

    /// Parse an optional visibility prefix: `public`, `public(package)`,
    /// or nothing (returning `Visibility::Private`). Consumes the
    /// tokens on success; leaves them alone if no `public` keyword.
    fn parse_optional_visibility(&mut self) -> Result<Visibility, ParseError> {
        if !matches!(self.peek(), TokKind::KwPublic) {
            return Ok(Visibility::Private);
        }
        self.bump(); // public
        if matches!(self.peek(), TokKind::LParen) {
            self.bump(); // (
            // Only `package` is accepted inside public(...) today.
            // Future work may add effect-scoped variants.
            match self.peek() {
                TokKind::KwPackage => {
                    self.bump();
                }
                other => {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: describe_token(other),
                            expected: "`package` inside `public(...)` (the only supported variant today)".into(),
                        },
                        span: self.peek_span(),
                    });
                }
            }
            self.expect(TokKind::RParen, "`)` after `public(package)`")?;
            Ok(Visibility::PublicPackage)
        } else {
            Ok(Visibility::Public)
        }
    }

    // -- shared helpers -----------------------------------------

    /// Parse `( )` or `( param (, param)* )`.
    pub(super) fn parse_params(&mut self) -> Result<Vec<Param>, ParseError> {
        self.expect(TokKind::LParen, "`(` to open parameter list")?;
        let mut params = Vec::new();
        if !matches!(self.peek(), TokKind::RParen) {
            params.push(self.parse_param()?);
            while matches!(self.peek(), TokKind::Comma) {
                self.bump();
                if matches!(self.peek(), TokKind::RParen) {
                    break; // allow trailing comma
                }
                params.push(self.parse_param()?);
            }
        }
        let close_span = self.peek_span();
        if matches!(self.peek(), TokKind::Assign) {
            return Err(crate::another_language::told("a value for a parameter to have when none is given", "each call gives every value, and `Option<Int>` is the type of one that may be `None`", close_span));
        }
        if !matches!(self.peek(), TokKind::RParen) {
            return Err(ParseError {
                kind: ParseErrorKind::UnclosedParen,
                span: close_span,
            });
        }
        self.bump();
        Ok(params)
    }

    fn parse_param(&mut self) -> Result<Param, ParseError> {
        let start = self.peek_span();
        let (name, name_span) = self.expect_ident()?;
        self.expect(TokKind::Colon, "`:` between parameter name and type")?;
        let ty = self.parse_type_ref()?;
        // The refinement a field takes, between the type and the ownership.
        let refinement = self.parse_field_refinement()?;
        let ownership = self.parse_optional_ownership_annotation()?;
        let end = ownership.as_ref().map(|o| o.span).unwrap_or_else(|| ty.span());
        Ok(Param {
            name: Ident::new(name, name_span),
            ty,
            refinement,
            ownership,
            span: start.merge(end),
        })
    }

    pub(super) fn parse_optional_ownership_annotation(
        &mut self,
    ) -> Result<Option<OwnershipAnnotation>, ParseError> {
        if !matches!(self.peek(), TokKind::At) {
            return Ok(None);
        }
        let start = self.peek_span();
        self.bump(); // @
        let (mode_name, mode_span) = self.expect_ident()?;
        let mode = match mode_name.as_str() {
            "owned" => OwnershipMode::Owned,
            "borrowed" => OwnershipMode::Borrowed,
            "shared" => OwnershipMode::Shared,
            "static" => OwnershipMode::Static,
            _ => {
                return Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: format!("ownership annotation `@{mode_name}`"),
                        expected:
                            "one of `@owned`, `@borrowed`, `@shared`, or `@static`".into(),
                    },
                    span: mode_span,
                });
            }
        };

        let lifetime = if matches!(mode, OwnershipMode::Borrowed)
            && matches!(self.peek(), TokKind::Lt)
        {
            self.bump(); // <
            self.expect(TokKind::Apostrophe, "`'` before borrowed lifetime name")?;
            let (lifetime, _) = self.expect_ident()?;
            self.expect(TokKind::Gt, "`>` after borrowed lifetime")?;
            Some(lifetime)
        } else {
            None
        };
        let end = self.prev_span();
        Ok(Some(OwnershipAnnotation {
            mode,
            lifetime,
            span: start.merge(end),
        }))
    }
}

