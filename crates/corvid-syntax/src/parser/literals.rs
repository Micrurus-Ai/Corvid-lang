//! Numeric literal helpers — confidence / positive-int / cost.
//!
//! Cross-cutting helpers used by prompt stream settings, route
//! arms, progressive thresholds, eval assertions, model fields,
//! and `@cost` / `@budget` constraints. Each parses a single
//! numeric token (optionally with a leading `$`) and produces a
//! typed value.
//!
//! Extracted from `parser.rs` as part of Phase 20i responsibility
//! decomposition.

use super::{describe_token, Parser};
use crate::errors::{ParseError, ParseErrorKind};
use crate::token::TokKind;
use corvid_ast::Span;

impl<'a> Parser<'a> {
    pub(super) fn parse_confidence_literal(&mut self) -> Result<f64, ParseError> {
        let span = self.peek_span();
        match self.peek().clone() {
            TokKind::Float { value, .. } => {
                self.bump();
                Ok(value)
            }
            TokKind::Int(value) => {
                self.bump();
                Ok(value as f64)
            }
            other => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(&other),
                    expected: "a numeric confidence literal".into(),
                },
                span,
            }),
        }
    }

    /// Float-or-int literal with its span (slice 46a) — used by
    /// the sampling modifiers so range errors land on the literal.
    pub(super) fn expect_string_literal(
        &mut self,
        expected: &str,
    ) -> Result<(String, Span), ParseError> {
        let span = self.peek_span();
        match self.peek().clone() {
            TokKind::StringLit(value) => {
                self.bump();
                Ok((value, span))
            }
            other => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(&other),
                    expected: expected.into(),
                },
                span,
            }),
        }
    }

    pub(super) fn expect_float_literal(
        &mut self,
        expected: &str,
    ) -> Result<(f64, Span), ParseError> {
        let span = self.peek_span();
        match self.peek().clone() {
            TokKind::Float { value, .. } => {
                self.bump();
                Ok((value, span))
            }
            TokKind::Int(value) => {
                self.bump();
                Ok((value as f64, span))
            }
            other => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(&other),
                    expected: expected.into(),
                },
                span,
            }),
        }
    }

    pub(super) fn expect_positive_int_literal(
        &mut self,
        expected: &str,
    ) -> Result<(u64, Span), ParseError> {
        let span = self.peek_span();
        match self.peek().clone() {
            TokKind::Int(value) if value > 0 => {
                self.bump();
                Ok((value as u64, span))
            }
            other => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(&other),
                    expected: expected.into(),
                },
                span,
            }),
        }
    }

    /// `$0.15`: a dollar amount read from its written digits, so it is
    /// exactly what the source says, never the nearest float (exact money
    /// EM-3, XM-3b). Every `$` amount in the grammar is read here.
    pub(super) fn parse_cost_literal(&mut self) -> Result<corvid_decimal::Decimal, ParseError> {
        self.expect(TokKind::Dollar, "`$` before cost literal")?;
        let span = self.peek_span();
        match self.peek().clone() {
            TokKind::Int(n) => {
                self.bump();
                Ok(corvid_decimal::Decimal::from_int(n))
            }
            TokKind::Float { text, .. } => match corvid_decimal::Decimal::parse(&text) {
                Ok(amount) => {
                    self.bump();
                    Ok(amount)
                }
                Err(error) => Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: format!("`${text}` ({error})"),
                        expected: "a dollar amount of at most 38 digits, 28 of them after the point".into(),
                    },
                    span,
                }),
            },
            other => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(&other),
                    expected: "a numeric cost literal after `$`".into(),
                },
                span,
            }),
        }
    }
}
