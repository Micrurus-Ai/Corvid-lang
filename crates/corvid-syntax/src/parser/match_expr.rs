//! `match` expression parsing (slice 45i).
//!
//! ```text
//! match_expr ::= 'match' expr ':' INDENT match_arm+ DEDENT
//! match_arm  ::= pattern ('if' expr)? '->' expr NEWLINE
//! pattern    ::= literal
//!              | '_'                                # wildcard
//!              | IDENT                              # binding
//!              | IDENT '@' pattern                  # bind + narrow
//!              | IDENT '(' pattern (',' pattern)* ')'   # variant / Some / Ok / Err
//!              | IDENT '{' field_pattern (',' field_pattern)* (',' '..')? '}'
//! ```
//!
//! Mirrors `replay_expr.rs`'s block-in-expression shape: the arms
//! live in an `INDENT … DEDENT` block that the expression parser
//! consumes explicitly.

use super::{describe_token, Parser};
use crate::errors::{ParseError, ParseErrorKind};
use crate::token::TokKind;
use corvid_ast::{Expr, FieldPattern, Ident, Literal, MatchArm, Pattern, Stmt};

impl<'a> Parser<'a> {
    pub(super) fn parse_match_expr(&mut self) -> Result<Expr, ParseError> {
        let start = self.peek_span();
        self.bump(); // `match`

        let scrutinee = self.parse_expr()?;
        self.expect(TokKind::Colon, "`:` after `match <expr>`")?;
        self.expect_newline()?;

        if !matches!(self.peek(), TokKind::Indent) {
            return Err(ParseError {
                kind: ParseErrorKind::ExpectedBlock,
                span: self.peek_span(),
            });
        }
        self.bump(); // Indent

        let mut arms: Vec<MatchArm> = Vec::new();
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
                break;
            }
            arms.push(self.parse_match_arm()?);
        }

        let end = self.peek_span();
        if matches!(self.peek(), TokKind::Dedent) {
            self.bump();
        }
        // The arm block's DEDENT terminates the enclosing statement.
        self.block_expr_terminated = true;
        if arms.is_empty() {
            return Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: "a `match` with no arms".into(),
                    expected: "at least one `pattern -> expr` arm".into(),
                },
                span: start.merge(end),
            });
        }

        Ok(Expr::Match {
            scrutinee: Box::new(scrutinee),
            arms,
            from_if_else: false,
            span: start.merge(end),
        })
    }

    fn parse_match_arm(&mut self) -> Result<MatchArm, ParseError> {
        let start = self.peek_span();
        if matches!(self.peek(), TokKind::Ident(word) if word == "case" || word == "default") && !matches!(self.peek_ahead(1), TokKind::Arrow | TokKind::At) {
            return Err(crate::another_language::told("`case`", "each arm is `pattern -> value`, such as `1 -> \"one\"`, and `_ -> \"more\"` is for the rest", start));
        }
        let pattern = self.parse_pattern()?;
        let guard = if matches!(self.peek(), TokKind::KwIf) {
            self.bump();
            Some(self.parse_expr_with_lambda_stop(super::LambdaStop::ArrowEndsGuard)?)
        } else {
            None
        };
        self.expect(TokKind::Arrow, "`->` between pattern and arm body")?;
        if let Some(body) = self.block_arm_refused() {
            return Ok(MatchArm { pattern, guard, span: start.merge(body.span()), body });
        }
        // An arm gives a value. `-> return x` is said once and read as
        // `-> x`, so the rest of the match is still checked.
        if matches!(self.peek(), TokKind::KwReturn) {
            self.errors.push(ParseError { kind: ParseErrorKind::ReturnInMatchArm, span: self.peek_span() });
            self.bump();
        }
        // `-> pass` is said once and read as `-> nothing`.
        if matches!(self.peek(), TokKind::KwPass) {
            let span = self.peek_span();
            self.errors.push(ParseError { kind: ParseErrorKind::PassInMatchArm, span });
            self.bump();
            self.expect_newline()?;
            return Ok(MatchArm { pattern, guard, body: Expr::Literal { value: Literal::Nothing, span }, span: start.merge(span) });
        }
        let body = self.parse_expr_with_lambda_stop(super::LambdaStop::NeedsParentheses("a match arm's result"))?;
        let end = body.span();
        self.expect_newline()?;
        Ok(MatchArm {
            pattern,
            guard,
            body,
            span: start.merge(end),
        })
    }

    /// An arm whose arrow ends the line and whose body is an indented
    /// block. It is refused by name and its block is read, so the arms
    /// after it are read as arms.
    ///
    /// The rest of the file is still checked after a parse error, so the
    /// arm needs a value that does not start errors of its own: the value
    /// its last `return` or closing expression gives, which is what the
    /// author meant the arm to give. It is never run. A block that binds
    /// names of its own can still leave one undefined in that value.
    fn block_arm_refused(&mut self) -> Option<Expr> {
        if !matches!(self.peek(), TokKind::Newline) || !matches!(self.peek_ahead(1), TokKind::Indent) {
            return None;
        }
        let span = self.peek_span();
        self.errors.push(ParseError { kind: ParseErrorKind::BlockInMatchArm, span });
        self.bump(); // Newline
        self.bump(); // Indent
        let meant = match self.parse_block_after_indent(span) {
            Ok(block) => block.stmts.into_iter().rev().find_map(|stmt| match stmt {
                Stmt::Return { value: Some(value), .. } => Some(value),
                Stmt::Expr { expr, .. } => Some(expr),
                _ => None,
            }),
            Err(e) => {
                self.errors.push(e);
                None
            }
        };
        Some(meant.unwrap_or(Expr::Literal { value: Literal::Nothing, span }))
    }

    /// A number just read in a pattern, followed by a unit word, is a
    /// duration literal (`30 seconds -> ...`), as it is in an expression.
    /// The grammar reference has always listed it (`literal_pattern ::=
    /// literal`, and a duration is a literal); the parser read only the
    /// number and then refused the unit word.
    fn duration_pattern(&mut self, count: String, start: corvid_ast::Span) -> Option<Pattern> {
        let TokKind::Ident(word) = self.peek() else { return None };
        corvid_ast::duration_unit(word)?;
        let unit = word.clone();
        self.bump();
        Some(Pattern::Literal { value: Literal::Duration { count, unit }, span: start.merge(self.prev_span()) })
    }

    pub(super) fn parse_pattern(&mut self) -> Result<Pattern, ParseError> {
        let start = self.peek_span();
        match self.peek().clone() {
            TokKind::Int(v) => {
                self.bump();
                if let Some(duration) = self.duration_pattern(v.to_string(), start) {
                    return Ok(duration);
                }
                Ok(Pattern::Literal {
                    value: Literal::Int(v),
                    span: start,
                })
            }
            TokKind::Float { value: v, text } => {
                self.bump();
                if let Some(duration) = self.duration_pattern(text.clone(), start) {
                    return Ok(duration);
                }
                Ok(Pattern::Literal {
                    value: Literal::Float { value: v, text },
                    span: start,
                })
            }
            TokKind::Minus => {
                // Negative numeric literal pattern.
                self.bump();
                match self.peek().clone() {
                    TokKind::Int(v) => {
                        self.bump();
                        Ok(Pattern::Literal {
                            value: Literal::Int(-v),
                            span: start.merge(self.prev_span()),
                        })
                    }
                    TokKind::Float { value: v, text } => {
                        self.bump();
                        Ok(Pattern::Literal {
                            value: Literal::Float { value: -v, text: format!("-{text}") },
                            span: start.merge(self.prev_span()),
                        })
                    }
                    other => Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: describe_token(&other),
                            expected: "a numeric literal after `-` in a pattern".into(),
                        },
                        span: self.peek_span(),
                    }),
                }
            }
            TokKind::StringLit(s) => {
                self.bump();
                Ok(Pattern::Literal {
                    value: Literal::String(s),
                    span: start,
                })
            }
            TokKind::KwTrue => {
                self.bump();
                Ok(Pattern::Literal {
                    value: Literal::Bool(true),
                    span: start,
                })
            }
            TokKind::KwFalse => {
                self.bump();
                Ok(Pattern::Literal {
                    value: Literal::Bool(false),
                    span: start,
                })
            }
            TokKind::Ident(name) => {
                self.bump();
                let name_span = start;
                if name == "_" {
                    return Ok(Pattern::Wildcard { span: name_span });
                }
                // `lib.Red`, `lib.Shade(n)`: a variant of a sum type the
                // module imported as `lib` declares.
                let (module, name, name_span) = if matches!(self.peek(), TokKind::Dot) && matches!(self.peek_ahead(1), TokKind::Ident(_)) {
                    self.bump(); // .
                    let (variant, variant_span) = self.expect_ident()?;
                    (Some(Ident::new(name, name_span)), variant, variant_span)
                } else {
                    (None, name, name_span)
                };
                if module.is_some() && matches!(self.peek(), TokKind::At | TokKind::LBrace) {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: describe_token(self.peek()),
                            expected: "a variant of the module: `lib.Red` or `lib.Shade(n)`".into(),
                        },
                        span: self.peek_span(),
                    });
                }
                match self.peek() {
                    // `x @ pattern` — bind the whole value, then narrow.
                    TokKind::At => {
                        self.bump();
                        let inner = self.parse_pattern()?;
                        let span = name_span.merge(self.prev_span());
                        Ok(Pattern::At {
                            name: Ident::new(name, name_span),
                            inner: Box::new(inner),
                            span,
                        })
                    }
                    // `Approved(p1, ...)` — variant / Some / Ok / Err.
                    TokKind::LParen => {
                        self.bump();
                        let mut args = Vec::new();
                        if !matches!(self.peek(), TokKind::RParen) {
                            args.push(self.parse_pattern()?);
                            while matches!(self.peek(), TokKind::Comma) {
                                self.bump();
                                if matches!(self.peek(), TokKind::RParen) {
                                    break;
                                }
                                args.push(self.parse_pattern()?);
                            }
                        }
                        self.expect(TokKind::RParen, "`)` after variant pattern fields")?;
                        let span = start.merge(self.prev_span());
                        Ok(Pattern::Variant {
                            name: Ident::new(name, name_span),
                            module,
                            args,
                            span,
                        })
                    }
                    // `Decision { refund: true, amount, .. }`.
                    TokKind::LBrace => {
                        self.bump();
                        let mut fields: Vec<FieldPattern> = Vec::new();
                        let mut rest = false;
                        loop {
                            self.skip_newlines();
                            if matches!(self.peek(), TokKind::RBrace) {
                                break;
                            }
                            // `..` rest marker (two dots).
                            if matches!(self.peek(), TokKind::Dot) {
                                self.bump();
                                self.expect(TokKind::Dot, "`..` rest marker in record pattern")?;
                                rest = true;
                                if matches!(self.peek(), TokKind::Comma) {
                                    self.bump();
                                }
                                continue;
                            }
                            let fstart = self.peek_span();
                            let (fname, fname_span) = self.expect_ident()?;
                            let sub = if matches!(self.peek(), TokKind::Colon) {
                                self.bump();
                                Some(self.parse_pattern()?)
                            } else {
                                None // shorthand: binds the field name
                            };
                            fields.push(FieldPattern {
                                name: Ident::new(fname, fname_span),
                                pattern: sub,
                                span: fstart.merge(self.prev_span()),
                            });
                            if matches!(self.peek(), TokKind::Comma) {
                                self.bump();
                            } else {
                                break;
                            }
                        }
                        self.expect(TokKind::RBrace, "`}` after record pattern")?;
                        let span = name_span.merge(self.prev_span());
                        Ok(Pattern::Record {
                            name: Ident::new(name, name_span),
                            fields,
                            rest,
                            span,
                        })
                    }
                    // Bare identifier: unit variant OR binding — the
                    // resolver disambiguates (a name resolving to a
                    // variant/None is a variant pattern; anything else
                    // binds).
                    _ => Ok(Pattern::Name {
                        name: Ident::new(name, name_span),
                        module,
                        span: start.merge(name_span),
                    }),
                }
            }
            // `Err(error) -> error`: a reserved word as the name a pattern
            // binds. It is reported once and read as the name, so the arms
            // after it are read too.
            other => if let Some((name, name_span)) = self.reserved_word_as_name() {
                Ok(Pattern::Name { name: Ident::new(name, name_span), module: None, span: name_span })
            } else { Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(&other),
                    expected: "a pattern: literal, `_`, a binding name, `Variant(...)`, or `Type { ... }`"
                        .into(),
                },
                span: start,
            }) },
        }
    }
}
