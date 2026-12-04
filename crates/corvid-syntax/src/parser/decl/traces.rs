//! The `traces:` declaration (lineage L3): `traces: none`, or a block
//! saying where a served program keeps its run traces and how long.
//!
//! ```text
//! traces:
//!     location: env("TRACE_DIR")
//!     keep: 30 days
//!     export: otlp(env("OTEL_EXPORTER_OTLP_ENDPOINT"))
//! ```
//!
//! `traces` is contextual: only `traces:` at the start of a declaration
//! is this block, so `traces` stays an ordinary name everywhere else.

use crate::errors::{ParseError, ParseErrorKind};
use crate::parser::{describe_token, Parser};
use crate::token::TokKind;
use corvid_ast::{DatabaseLocation, TraceExport, TraceRecording, TracesDecl};

impl<'a> Parser<'a> {
    /// Whether the next tokens begin a `traces:` declaration.
    pub(super) fn at_traces_decl(&self) -> bool {
        matches!(self.peek(), TokKind::Ident(word) if word == "traces") && matches!(self.peek_ahead(1), TokKind::Colon)
    }

    pub(super) fn parse_traces_decl(&mut self) -> Result<TracesDecl, ParseError> {
        let start = self.peek_span();
        self.bump(); // traces
        self.expect(TokKind::Colon, "`:` after `traces`")?;
        if self.peek_ident_is("none") {
            self.bump();
            let span = start.merge(self.prev_span());
            self.expect_newline()?;
            return Ok(TracesDecl { recording: None, span });
        }
        self.expect_newline()?;
        self.expect_block_start()?;
        let mut recording = TraceRecording { location: None, keep: None, export: None, span: start };
        while !matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
            self.skip_newlines();
            if matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
                break;
            }
            if let Err(e) = self.parse_traces_item(&mut recording) {
                self.errors.push(e);
                self.sync_to_statement_boundary();
            }
        }
        let end = self.peek_span();
        if matches!(self.peek(), TokKind::Dedent) {
            self.bump();
        }
        let span = start.merge(end);
        recording.span = span;
        Ok(TracesDecl { recording: Some(recording), span })
    }

    fn parse_traces_item(&mut self, recording: &mut TraceRecording) -> Result<(), ParseError> {
        let (item, item_span) = self.expect_ident()?;
        self.expect(TokKind::Colon, "`:` after a `traces` item")?;
        // Each item decides something consequential (where people's data
        // goes, how long it stays, who receives it), so a second one is an
        // error, never a silent replacement.
        let given = match item.as_str() {
            "location" => recording.location.is_some(),
            "keep" => recording.keep.is_some(),
            "export" => recording.export.is_some(),
            _ => false,
        };
        if given {
            return Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: format!("a second `{item}:`"),
                    expected: format!("one `{item}:` in a `traces:` block; remove the other"),
                },
                span: item_span,
            });
        }
        match item.as_str() {
            "location" => recording.location = Some(self.parse_database_location()?),
            "keep" => {
                let at = self.peek_span();
                let expected = |got: &TokKind, span| ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: describe_token(got),
                        expected: "how long a trace is kept, as in `keep: 720 hours`".into(),
                    },
                    span,
                };
                let count = match self.peek().clone() {
                    TokKind::Int(n) => {
                        self.bump();
                        n.to_string()
                    }
                    other => return Err(expected(&other, self.peek_span())),
                };
                let unit = match self.peek().clone() {
                    TokKind::Ident(word) if corvid_ast::duration_unit(&word).is_some() => {
                        self.bump();
                        word
                    }
                    other => return Err(expected(&other, self.peek_span())),
                };
                recording.keep = Some((count, unit, at.merge(self.prev_span())));
            }
            // `export: otlp(env("NAME"))` (lineage L4). The collector's
            // address always comes from the deployment's environment.
            "export" => {
                let at = self.peek_span();
                let (kind, kind_span) = self.expect_ident()?;
                if kind != "otlp" {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: format!("`{kind}`"),
                            expected: "`otlp(env(\"OTEL_EXPORTER_OTLP_ENDPOINT\"))`, the one export a `traces:` block takes".into(),
                        },
                        span: kind_span,
                    });
                }
                self.expect(TokKind::LParen, "`(` after `otlp`")?;
                let address_at = self.peek_span();
                let endpoint_env = match self.parse_database_location()? {
                    DatabaseLocation::Env(name) => name,
                    DatabaseLocation::Path(_) => {
                        return Err(ParseError {
                            kind: ParseErrorKind::UnexpectedToken {
                                got: "a written address".into(),
                                expected: "the collector's address from the environment, as `env(\"OTEL_EXPORTER_OTLP_ENDPOINT\")`, so each deployment names its own".into(),
                            },
                            span: address_at.merge(self.prev_span()),
                        })
                    }
                };
                // `, auth: <connector auth>` (collector credentials CC-1):
                // the connector forms, through the connector rule.
                let auth = if matches!(self.peek(), TokKind::Comma) {
                    self.bump();
                    let (word, word_span) = self.expect_ident()?;
                    if word != "auth" {
                        return Err(ParseError {
                            kind: ParseErrorKind::UnexpectedToken {
                                got: format!("`{word}`"),
                                expected: "`auth:`, the collector's credential, as in `auth: header(\"x-honeycomb-team\", secret(\"HONEYCOMB_API_KEY\"))`".into(),
                            },
                            span: word_span,
                        });
                    }
                    self.expect(TokKind::Colon, "`:` after `auth`")?;
                    Some(self.parse_connector_auth()?)
                } else {
                    None
                };
                self.expect(TokKind::RParen, "`)` to close `otlp(...)`")?;
                recording.export = Some(TraceExport { endpoint_env, auth, span: at.merge(self.prev_span()) });
            }
            other => {
                return Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: format!("`traces` item `{other}`"),
                        expected: "`location`, `keep` or `export`".into(),
                    },
                    span: item_span,
                })
            }
        }
        self.expect_newline()
    }
}
