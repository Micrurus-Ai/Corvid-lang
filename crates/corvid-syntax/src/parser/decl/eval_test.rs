//! `eval`, `test`, `fixture`, and `mock` declaration parsing —
//! plus the shared assertion-block parser and the
//! `assert ...` / `assert_snapshot ...` line grammar that lives
//! at the foot of an eval/test body.

use crate::errors::{ParseError, ParseErrorKind};
use crate::parser::{describe_token, Parser};
use crate::token::TokKind;
use corvid_ast::{
    BinaryOp, Block, CheckApprovals, EvalAssert, EvalDecl, FixtureDecl, Ident, MockDecl, RefusalReason, Span, TestCaller, TestDecl,
};

/// The lines that head a test's or an eval's body: what it answers at an
/// `approve`, and who is calling.
#[derive(Default)]
struct CheckHeader {
    approvals: Option<CheckApprovals>,
    caller: Option<TestCaller>,
}

impl<'a> Parser<'a> {
    pub(super) fn parse_eval_decl(&mut self) -> Result<EvalDecl, ParseError> {
        let start = self.peek_span();
        self.bump(); // eval

        let (name, name_span) = self.expect_ident()?;
        let (header, body, assertions, end) = self.parse_assertion_block("eval")?;
        if let Some(caller) = header.caller {
            return Err(ParseError {
                kind: ParseErrorKind::TestCallerLine {
                    problem: "an `eval` cannot say who is calling yet: a `caller:` line is for a `test`. Write this check as a `test`".into(),
                },
                span: caller.span,
            });
        }
        let approvals = header.approvals;

        Ok(EvalDecl {
            name: Ident::new(name, name_span),
            approvals,
            body,
            assertions,
            span: start.merge(end),
        })
    }

    pub(super) fn parse_test_decl(&mut self) -> Result<TestDecl, ParseError> {
        let start = self.peek_span();
        self.bump(); // test

        if matches!(self.peek(), TokKind::StringLit(_)) {
            return Err(crate::another_language::told("a test's name in quotes", "it is a name like any other: `test two_is_two:`", self.peek_span()));
        }
        let (name, name_span) = self.expect_ident()?;
        if matches!(self.peek(), TokKind::LParen) {
            return Err(crate::another_language::told("brackets after a test's name", "a test is given nothing: `test two_is_two:`", self.peek_span()));
        }
        let trace_fixture = if self.peek_ident_is("from_trace") {
            self.bump();
            match self.peek().clone() {
                TokKind::StringLit(path) => {
                    self.bump();
                    Some(path)
                }
                other => {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: describe_token(&other),
                            expected: "a string trace fixture path after `from_trace`".into(),
                        },
                        span: self.peek_span(),
                    });
                }
            }
        } else {
            None
        };
        let (header, body, assertions, end) = self.parse_assertion_block("test")?;

        Ok(TestDecl {
            name: Ident::new(name, name_span),
            trace_fixture,
            approvals: header.approvals,
            caller: header.caller,
            body,
            assertions,
            span: start.merge(end),
        })
    }

    pub(super) fn parse_fixture_decl(&mut self) -> Result<FixtureDecl, ParseError> {
        let start = self.peek_span();
        self.bump(); // fixture

        let (name, name_span) = self.expect_ident()?;
        let params = self.parse_params()?;
        self.expect(TokKind::Arrow, "`->` before fixture return type")?;
        let return_ty = self.parse_type_ref()?;
        self.expect(TokKind::Colon, "`:` after fixture signature")?;
        self.expect_newline()?;

        let body = self.parse_indented_block()?;
        let end = body.span;
        Ok(FixtureDecl {
            name: Ident::new(name, name_span),
            params,
            return_ty,
            body,
            span: start.merge(end),
        })
    }

    pub(super) fn parse_mock_decl(&mut self) -> Result<MockDecl, ParseError> {
        let start = self.peek_span();
        self.bump(); // mock

        // The target is written the way a call to it is: `lookup`, or
        // `ai.lookup` for a member of a module imported whole as `ai`.
        let (first, first_span) = self.expect_ident()?;
        let (module, target) = if matches!(self.peek(), TokKind::Dot) {
            self.bump();
            let (member, member_span) = self.expect_ident()?;
            (Some(Ident::new(first, first_span)), Ident::new(member, member_span))
        } else {
            (None, Ident::new(first, first_span))
        };
        if matches!(self.peek(), TokKind::Dot) {
            return Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(self.peek()),
                    expected: "`(` after the mock's name: a mock names a tool or a prompt as a call does, `mock lookup(...)` or, through a module imported whole, `mock ai.lookup(...)`".into(),
                },
                span: self.peek_span(),
            });
        }
        let params = self.parse_params()?;
        self.expect(TokKind::Arrow, "`->` before mock return type")?;
        let return_ty = self.parse_type_ref()?;
        let effect_row = self.parse_uses_clause()?;
        self.expect(TokKind::Colon, "`:` after mock signature")?;
        self.expect_newline()?;

        let body = self.parse_indented_block()?;
        let end = body.span;
        Ok(MockDecl {
            module,
            target,
            params,
            return_ty,
            body,
            effect_row,
            span: start.merge(end),
        })
    }

    fn parse_assertion_block(
        &mut self,
        decl_kind: &'static str,
    ) -> Result<(CheckHeader, Block, Vec<EvalAssert>, Span), ParseError> {
        let start = self.peek_span();
        self.expect(TokKind::Colon, &format!("`:` after {decl_kind} name"))?;
        self.expect_newline()?;

        if !matches!(self.peek(), TokKind::Indent) {
            return Err(ParseError {
                kind: ParseErrorKind::ExpectedBlock,
                span: self.peek_span(),
            });
        }
        self.bump(); // Indent

        // `approvals:` and `caller:` head the body, each at most once and
        // in either order.
        let mut header = CheckHeader::default();
        loop {
            self.skip_newlines();
            let line = self.peek_span();
            if let Some(approvals) = self.parse_check_approvals()? {
                if header.approvals.is_some() {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: "a second `approvals:` line".into(),
                            expected: format!("one `approvals:` line in a {decl_kind}"),
                        },
                        span: line,
                    });
                }
                header.approvals = Some(approvals);
                continue;
            }
            if self.at_test_caller_line() {
                let caller = self.parse_test_caller()?;
                if header.caller.is_some() {
                    return Err(ParseError {
                        kind: ParseErrorKind::TestCallerLine {
                            problem: format!("this {decl_kind} already says who is calling, and it has one caller; write another {decl_kind} to call as someone else"),
                        },
                        span: caller.span,
                    });
                }
                header.caller = Some(caller);
                continue;
            }
            break;
        }

        let mut stmts = Vec::new();
        let mut assertions = Vec::new();
        let mut saw_assert = false;

        while !matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
            self.skip_newlines();
            if matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
                break;
            }
            if self.at_test_caller_line() {
                return Err(ParseError {
                    kind: ParseErrorKind::TestCallerLine {
                        problem: format!("the `caller:` line goes at the top of the {decl_kind}, before any setup line or assertion; move it up"),
                    },
                    span: self.peek_span(),
                });
            }
            if matches!(self.peek(), TokKind::KwAssert | TokKind::KwAssertSnapshot) {
                saw_assert = true;
                assertions.push(self.parse_eval_assertion_line()?);
                continue;
            }
            if saw_assert {
                // Said once per line. The line is kept with the setup, as
                // the message says to move it, so the names it binds are
                // known to the assertions after it and the rest of the
                // file is checked without errors this one caused.
                self.errors.push(ParseError {
                    kind: ParseErrorKind::SetupAfterAssertion { declaration: decl_kind.to_string() },
                    span: self.peek_span(),
                });
            }
            stmts.push(self.parse_stmt()?);
        }

        let end = self.peek_span();
        if matches!(self.peek(), TokKind::Dedent) {
            self.bump();
        }

        Ok((
            header,
            Block {
                stmts,
                span: start.merge(end),
            },
            assertions,
            end,
        ))
    }

    /// `approvals: approve all` or `approvals: deny all`, among the
    /// body's first lines. `approvals` is an ordinary name elsewhere, so
    /// the line is read only when `approve` or `deny` follows the colon.
    fn parse_check_approvals(&mut self) -> Result<Option<CheckApprovals>, ParseError> {
        let decides = match self.peek_ahead(2) {
            TokKind::KwApprove => Some(CheckApprovals::ApproveAll),
            TokKind::Ident(word) if word == "deny" => Some(CheckApprovals::DenyAll),
            _ => None,
        };
        let (true, TokKind::Colon, Some(decision)) = (self.peek_ident_is("approvals"), self.peek_ahead(1).clone(), decides) else {
            return Ok(None);
        };
        self.bump(); // approvals
        self.bump(); // :
        self.bump(); // approve | deny
        if !self.peek_ident_is("all") {
            return Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(self.peek()),
                    expected: "`all`: write `approvals: approve all` or `approvals: deny all`".into(),
                },
                span: self.peek_span(),
            });
        }
        self.bump(); // all
        self.expect_newline()?;
        Ok(Some(decision))
    }

    fn parse_eval_assertion_line(&mut self) -> Result<EvalAssert, ParseError> {
        if matches!(self.peek(), TokKind::KwAssertSnapshot) {
            return self.parse_snapshot_assert();
        }
        self.parse_eval_assert()
    }

    fn parse_snapshot_assert(&mut self) -> Result<EvalAssert, ParseError> {
        let start = self.peek_span();
        self.bump(); // assert_snapshot
        let expr = self.parse_expr()?;
        let end = expr.span();
        self.expect_newline()?;
        Ok(EvalAssert::Snapshot {
            expr,
            span: start.merge(end),
        })
    }

    fn parse_eval_assert(&mut self) -> Result<EvalAssert, ParseError> {
        let start = self.peek_span();
        self.bump(); // assert

        let assert_node = match self.peek().clone() {
            TokKind::Ident(keyword) if keyword == "called" => {
                self.bump();
                let (first_name, first_span) = self.expect_ident()?;
                let first = Ident::new(first_name, first_span);
                if self.peek_ident_is("before") {
                    self.bump();
                    let (second_name, second_span) = self.expect_ident()?;
                    EvalAssert::Ordering {
                        before: first,
                        after: Ident::new(second_name, second_span),
                        span: start.merge(second_span),
                    }
                } else {
                    EvalAssert::Called {
                        tool: first,
                        span: start.merge(first_span),
                    }
                }
            }
            TokKind::Ident(keyword) if keyword == "similar" => {
                self.bump();
                let expr = self.parse_expr()?;
                self.expect(TokKind::Comma, "`,` between the compared values")?;
                let expected = self.parse_expr()?;
                if !self.peek_ident_is("min") {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: describe_token(self.peek()),
                            expected: "`min <float>` after the compared values".into(),
                        },
                        span: self.peek_span(),
                    });
                }
                self.bump(); // min
                let (min, min_span) = self.expect_float_literal("a similarity threshold 0..=1")?;
                if !(0.0..=1.0).contains(&min) {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: format!("min {min}"),
                            expected: "a similarity threshold between 0.0 and 1.0".into(),
                        },
                        span: min_span,
                    });
                }
                EvalAssert::Similar {
                    expr,
                    expected,
                    min,
                    span: start.merge(min_span),
                }
            }
            TokKind::Ident(keyword) if keyword == "judged" => {
                self.bump();
                let expr = self.parse_expr()?;
                self.expect(TokKind::Comma, "`,` before the judge criteria")?;
                let criteria = match self.peek().clone() {
                    TokKind::StringLit(s) => {
                        self.bump();
                        s
                    }
                    other => {
                        return Err(ParseError {
                            kind: ParseErrorKind::UnexpectedToken {
                                got: describe_token(&other),
                                expected: "a criteria string for the judge".into(),
                            },
                            span: self.peek_span(),
                        });
                    }
                };
                if !self.peek_ident_is("min") {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: describe_token(self.peek()),
                            expected: "`min <float>` after the criteria".into(),
                        },
                        span: self.peek_span(),
                    });
                }
                self.bump(); // min
                let (min, min_span) = self.expect_float_literal("a judge threshold 0..=1")?;
                if !(0.0..=1.0).contains(&min) {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: format!("min {min}"),
                            expected: "a judge threshold between 0.0 and 1.0".into(),
                        },
                        span: min_span,
                    });
                }
                EvalAssert::Judged {
                    expr,
                    criteria,
                    min,
                    span: start.merge(min_span),
                }
            }
            TokKind::Ident(keyword) if keyword == "approved" => {
                self.bump();
                let (label, span) = self.expect_ident()?;
                EvalAssert::Approved {
                    label: Ident::new(label, span),
                    span: start.merge(span),
                }
            }
            // `assert refused owner() because forbidden`. `refused` is an
            // ordinary name elsewhere, so the form is read only when a name
            // follows it: `assert refused == x` still compares a local.
            TokKind::Ident(keyword) if keyword == "refused" && matches!(self.peek_ahead(1), TokKind::Ident(_)) => {
                self.bump(); // refused
                let call = self.parse_expr()?;
                self.expect_contextual_ident("because")?;
                let reason_span = self.peek_span();
                let because = match self.peek() {
                    TokKind::Ident(word) if word == "signed_out" => RefusalReason::SignedOut,
                    TokKind::Ident(word) if word == "forbidden" => RefusalReason::Forbidden,
                    other => {
                        return Err(ParseError {
                            kind: ParseErrorKind::UnexpectedToken {
                                got: describe_token(other),
                                expected: "`signed_out` or `forbidden` after `because`".into(),
                            },
                            span: reason_span,
                        })
                    }
                };
                self.bump();
                EvalAssert::Refused { call, because, span: start.merge(reason_span) }
            }
            TokKind::Ident(keyword) if keyword == "cost" => {
                self.bump();
                let op = match self.peek() {
                    TokKind::Eq => BinaryOp::Eq,
                    TokKind::NotEq => BinaryOp::NotEq,
                    TokKind::Lt => BinaryOp::Lt,
                    TokKind::LtEq => BinaryOp::LtEq,
                    TokKind::Gt => BinaryOp::Gt,
                    TokKind::GtEq => BinaryOp::GtEq,
                    other => {
                        return Err(ParseError {
                            kind: ParseErrorKind::UnexpectedToken {
                                got: describe_token(other),
                                expected: "a comparison operator after `assert cost`".into(),
                            },
                            span: self.peek_span(),
                        })
                    }
                };
                self.bump();
                let bound_span = self.peek_span();
                let bound = self.parse_cost_literal()?;
                EvalAssert::Cost {
                    op,
                    bound,
                    span: start.merge(bound_span),
                }
            }
            _ => {
                let expr = self.parse_expr()?;
                // `assert refund("o1") stops at IssueRefund`: the call was
                // told no at that approval and stopped there.
                if self.peek_ident_is("stops") {
                    self.bump();
                    self.expect_contextual_ident("at")?;
                    let (label, label_span) = self.expect_ident()?;
                    EvalAssert::StopsAt {
                        call: expr,
                        label: Ident::new(label, label_span),
                        span: start.merge(label_span),
                    }
                } else {
                    let mut confidence = None;
                    let mut runs = None;
                    let mut end = expr.span();
                    if self.peek_ident_is("with") {
                        self.bump();
                        self.expect_contextual_ident("confidence")?;
                        confidence = Some(self.parse_confidence_literal()?);
                        self.expect_contextual_ident("over")?;
                        let (run_count, run_span) = self.expect_positive_int_literal("a positive run count")?;
                        self.expect_contextual_ident("runs")?;
                        runs = Some(run_count);
                        end = end.merge(run_span);
                    }
                    EvalAssert::Value {
                        expr,
                        confidence,
                        runs,
                        span: start.merge(end),
                    }
                }
            }
        };

        self.expect_newline()?;
        Ok(assert_node)
    }
}
