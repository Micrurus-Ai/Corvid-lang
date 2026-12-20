//! A test's `caller:` line: who calls the actions the test calls directly
//! (docs/proposals/a-test-calls-as-a-person.md).
//!
//! ```text
//! caller: signed_out
//!
//! caller:
//!     id: "ana"
//!     display_name: "Ana"
//!     permissions: ["board.edit"]
//!     roles: ["editor"]
//!     tenant: "acme"
//! ```
//!
//! `caller`, `signed_out` and every field name are ordinary names
//! elsewhere: the line is read only at the head of a test, when `caller:`
//! ends the line or is followed by `signed_out` alone.

use crate::errors::{ParseError, ParseErrorKind};
use crate::parser::{describe_token, Parser};
use crate::token::TokKind;
use corvid_ast::{Ident, Span, TestCaller, TestCallerWho, TestPerson};

/// The fields a caller can have, as a message lists them.
const FIELDS: &str = "`id`, `display_name`, `permissions`, `roles` and `tenant`";

fn caller_error(problem: impl Into<String>, span: Span) -> ParseError {
    ParseError { kind: ParseErrorKind::TestCallerLine { problem: problem.into() }, span }
}

impl<'a> Parser<'a> {
    /// Whether the next line is a `caller:` line.
    pub(super) fn at_test_caller_line(&self) -> bool {
        if !self.peek_ident_is("caller") || !matches!(self.peek_ahead(1), TokKind::Colon) {
            return false;
        }
        match self.peek_ahead(2) {
            TokKind::Newline => true,
            TokKind::Ident(word) if word == "signed_out" => {
                matches!(self.peek_ahead(3), TokKind::Newline | TokKind::Dedent | TokKind::Eof)
            }
            _ => false,
        }
    }

    /// The `caller:` line, at [`Self::at_test_caller_line`].
    pub(super) fn parse_test_caller(&mut self) -> Result<TestCaller, ParseError> {
        let span = self.peek_span();
        self.bump(); // caller
        self.bump(); // :
        if self.peek_ident_is("signed_out") {
            self.bump();
            self.expect_newline()?;
            return Ok(TestCaller { who: TestCallerWho::SignedOut, span });
        }
        self.expect_newline()?;
        if !matches!(self.peek(), TokKind::Indent) {
            return Err(caller_error(
                format!("write `caller: signed_out`, or the caller's fields on indented lines below `caller:`; a caller has {FIELDS}"),
                span,
            ));
        }
        self.bump(); // Indent

        let mut id = None;
        let mut display_name = None;
        let mut permissions = None;
        let mut roles = None;
        let mut tenant = None;
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
                break;
            }
            let field_span = self.peek_span();
            let field = match self.peek() {
                TokKind::Ident(name) => name.clone(),
                other => {
                    return Err(caller_error(
                        format!("expected a caller's field here, found {}; a caller has {FIELDS}", describe_token(other)),
                        field_span,
                    ))
                }
            };
            self.bump();
            self.expect(TokKind::Colon, &format!("`:` after `{field}`"))?;
            let written_twice = || caller_error(format!("`{field}` is written twice in this caller; keep one"), field_span);
            match field.as_str() {
                "id" | "display_name" | "tenant" => {
                    let slot = match field.as_str() {
                        "id" => &mut id,
                        "display_name" => &mut display_name,
                        _ => &mut tenant,
                    };
                    if slot.is_some() {
                        return Err(written_twice());
                    }
                    let (text, text_span) = self.caller_text(&field)?;
                    if text.is_empty() {
                        return Err(caller_error(format!("`{field}` is empty; a caller's `{field}` says who they are, so write one"), text_span));
                    }
                    *slot = Some(text);
                }
                "permissions" | "roles" => {
                    let slot = if field == "permissions" { &mut permissions } else { &mut roles };
                    if slot.is_some() {
                        return Err(written_twice());
                    }
                    *slot = Some(self.caller_list(&field)?);
                }
                _ => {
                    return Err(caller_error(format!("a caller has no field `{field}`; a caller has {FIELDS}"), field_span));
                }
            }
            self.expect_newline()?;
        }
        if matches!(self.peek(), TokKind::Dedent) {
            self.bump();
        }

        let missing: Vec<&str> = [("id", id.is_none()), ("display_name", display_name.is_none()), ("permissions", permissions.is_none())]
            .into_iter()
            .filter_map(|(name, missing)| missing.then_some(name))
            .collect();
        if !missing.is_empty() {
            let named = missing.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(" and ");
            return Err(caller_error(
                format!("this caller has no {named}; a signed-in caller needs `id`, `display_name` and `permissions` (write `permissions: []` for none)"),
                span,
            ));
        }
        let permissions: Vec<String> = permissions.unwrap_or_default().into_iter().map(|item| item.name).collect();
        Ok(TestCaller {
            who: TestCallerWho::Person(TestPerson {
                id: id.unwrap_or_default(),
                display_name: display_name.unwrap_or_default(),
                permissions,
                roles: roles.unwrap_or_default(),
                tenant,
            }),
            span,
        })
    }

    /// A caller field's text: one string literal.
    fn caller_text(&mut self, field: &str) -> Result<(String, Span), ParseError> {
        let span = self.peek_span();
        match self.peek().clone() {
            TokKind::StringLit(text) => {
                self.bump();
                Ok((text, span))
            }
            other => Err(caller_error(
                format!("`{field}` takes a string, like `{field}: \"ana\"`, not {}", describe_token(&other)),
                span,
            )),
        }
    }

    /// A caller field's list: string literals in brackets, each kept with
    /// where it is written.
    fn caller_list(&mut self, field: &str) -> Result<Vec<Ident>, ParseError> {
        let wrong = |got: &TokKind, span: Span| {
            caller_error(format!("`{field}` takes a list of strings, like `{field}: [\"board.edit\"]`, not {}", describe_token(got)), span)
        };
        if !matches!(self.peek(), TokKind::LBracket) {
            return Err(wrong(self.peek(), self.peek_span()));
        }
        self.bump(); // [
        let mut items = Vec::new();
        loop {
            let span = self.peek_span();
            match self.peek().clone() {
                TokKind::RBracket => {
                    self.bump();
                    return Ok(items);
                }
                TokKind::StringLit(text) => {
                    self.bump();
                    items.push(Ident::new(text, span));
                    match self.peek() {
                        TokKind::Comma => {
                            self.bump();
                        }
                        TokKind::RBracket => {}
                        other => return Err(wrong(other, self.peek_span())),
                    }
                }
                other => return Err(wrong(&other, span)),
            }
        }
    }
}
