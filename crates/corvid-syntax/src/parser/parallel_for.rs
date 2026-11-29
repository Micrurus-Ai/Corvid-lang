//! Dynamic fan-out parsing (B46).
//!
//! ```text
//! parallel_for ::= 'parallel' 'for' IDENT 'in' expr ',' 'at' 'most' expr ':'
//!                  INDENT expr NEWLINE DEDENT
//! ```
//!
//! `parallel`, `at` and `most` are contextual words. The body is one
//! expression: items run at once, and with one expression each there is
//! no outer local two of them could assign. Steps an item needs go in an
//! agent, as a `parallel:` arm's do.

use super::Parser;
use crate::errors::{ParseError, ParseErrorKind};
use crate::token::TokKind;
use corvid_ast::{Expr, Ident};

impl<'a> Parser<'a> {
    pub(super) fn parse_parallel_for(&mut self) -> Result<Expr, ParseError> {
        let start = self.peek_span();
        self.bump(); // `parallel`
        self.bump(); // `for`
        let var = match self.peek().clone() {
            TokKind::Ident(name) => {
                let span = self.bump().span;
                Ident::new(name, span)
            }
            other => {
                return Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: super::describe_token(&other),
                        expected: "a name for each item after `parallel for`".into(),
                    },
                    span: self.peek_span(),
                })
            }
        };
        self.expect(TokKind::KwIn, "`in` after `parallel for <name>`")?;
        let iterable = self.parse_expr()?;
        self.expect(TokKind::Comma, "`, at most <limit>` after the list: how many items may run at once")?;
        for word in ["at", "most"] {
            if !matches!(self.peek(), TokKind::Ident(w) if w == word) {
                return Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: super::describe_token(self.peek()),
                        expected: "`at most <limit>`: how many items may run at once".into(),
                    },
                    span: self.peek_span(),
                });
            }
            self.bump();
        }
        let limit = self.parse_expr()?;
        self.expect(TokKind::Colon, "`:` after `at most <limit>`")?;
        self.expect_newline()?;
        if !matches!(self.peek(), TokKind::Indent) {
            return Err(ParseError { kind: ParseErrorKind::ExpectedBlock, span: self.peek_span() });
        }
        self.bump(); // Indent
        self.skip_newlines();
        let body = self.parse_expr()?;
        self.skip_newlines();
        if !matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
            return Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: "a second line in a `parallel for` body".into(),
                    expected: "one expression, each item's result: items run at once, so put an item's \
                               steps in an agent and call it here"
                        .into(),
                },
                span: self.peek_span(),
            });
        }
        let end = self.peek_span();
        if matches!(self.peek(), TokKind::Dedent) {
            self.bump();
        }
        // The body's DEDENT ends the enclosing statement, as a `match`'s does.
        self.block_expr_terminated = true;
        Ok(Expr::ParallelFor {
            var,
            iterable: Box::new(iterable),
            limit: Box::new(limit),
            body: Box::new(body),
            span: start.merge(end),
        })
    }
}
