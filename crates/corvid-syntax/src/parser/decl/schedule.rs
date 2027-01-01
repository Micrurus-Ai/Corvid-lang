//! `schedule` declaration parsing: a cron schedule that calls an agent.

use crate::errors::{ParseError, ParseErrorKind};
use crate::parser::{describe_token, Parser};
use crate::token::TokKind;
use corvid_ast::{Ident, MissedRuns, ScheduleDecl, Span};

impl<'a> Parser<'a> {
    pub(super) fn parse_schedule_decl(&mut self) -> Result<ScheduleDecl, ParseError> {
        let start = self.peek_span();
        self.expect(TokKind::KwSchedule, "`schedule` declaration")?;
        let cron_span = self.peek_span();
        let cron = match self.peek().clone() {
            TokKind::StringLit(cron) => {
                self.bump();
                cron
            }
            other => {
                return Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: describe_token(&other),
                        expected: "when it runs, as a cron expression in quotes, such as `\"0 9 * * *\"` for nine each morning".into(),
                    },
                    span: cron_span,
                });
            }
        };
        self.expect(TokKind::KwZone, "`zone` after schedule cron expression")?;
        let zone_span = self.peek_span();
        let zone = match self.peek().clone() {
            TokKind::StringLit(zone) => {
                self.bump();
                zone
            }
            other => {
                return Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: describe_token(&other),
                        expected: "an IANA time zone string literal".into(),
                    },
                    span: zone_span,
                });
            }
        };
        self.expect(TokKind::Arrow, "`->` before schedule target")?;
        let (target, target_span) = self.expect_ident()?;
        self.expect(TokKind::LParen, "`(` after schedule target")?;
        let mut args = Vec::new();
        if !matches!(self.peek(), TokKind::RParen) {
            args.push(self.parse_expr()?);
            while matches!(self.peek(), TokKind::Comma) {
                self.bump();
                if matches!(self.peek(), TokKind::RParen) {
                    break;
                }
                args.push(self.parse_expr()?);
            }
        }
        self.expect(TokKind::RParen, "`)` after schedule target arguments")?;
        let effect_row = self.parse_uses_clause()?;
        let end = self.peek_span();
        // `:` then the policy block (schedule policy SP-1). A schedule
        // without one still parses, so the checker can name what it lacks.
        let (missed, retries) = if matches!(self.peek(), TokKind::Colon) {
            self.bump();
            self.parse_schedule_policy()?
        } else {
            self.expect_newline()?;
            (None, None)
        };
        Ok(ScheduleDecl {
            cron,
            zone,
            target: Ident::new(target, target_span),
            args,
            effect_row,
            missed,
            retries,
            span: start.merge(end),
        })
    }

    /// The indented `missed:` and `retries:` lines of a schedule, each at
    /// most once. `missed`, `retries` and the policy words are contextual.
    fn parse_schedule_policy(&mut self) -> Result<(Option<MissedRuns>, Option<u32>), ParseError> {
        self.expect_newline()?;
        if !matches!(self.peek(), TokKind::Indent) {
            return Err(ParseError { kind: ParseErrorKind::ExpectedBlock, span: self.peek_span() });
        }
        self.bump(); // Indent
        let mut missed = None;
        let mut retries = None;
        while !matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
            self.skip_newlines();
            if matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
                break;
            }
            let item_span = self.peek_span();
            let item = match self.peek().clone() {
                TokKind::Ident(word) if word == "missed" || word == "retries" => word,
                other => {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: describe_token(&other),
                            expected: "`missed:` or `retries:` in a schedule".into(),
                        },
                        span: item_span,
                    })
                }
            };
            self.bump();
            self.expect(TokKind::Colon, "`:` after a schedule policy item")?;
            let repeated = if item == "missed" { missed.is_some() } else { retries.is_some() };
            if repeated {
                return Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: format!("a second `{item}:`"),
                        expected: format!("at most one `{item}:` in a schedule"),
                    },
                    span: item_span,
                });
            }
            if item == "missed" {
                missed = Some(self.parse_missed_runs()?);
            } else {
                retries = Some(self.parse_policy_count("how many times a failed run is retried, as in `retries: 2`")?);
            }
            self.expect_newline()?;
        }
        if matches!(self.peek(), TokKind::Dedent) {
            self.bump();
        }
        Ok((missed, retries))
    }

    /// `skip`, `run once` or `run each, up to N`.
    fn parse_missed_runs(&mut self) -> Result<MissedRuns, ParseError> {
        const EXPECTED: &str = "`skip`, `run once` or `run each, up to N`";
        let refuse = |parser: &Self, span: Span| ParseError {
            kind: ParseErrorKind::UnexpectedToken { got: describe_token(parser.peek()), expected: EXPECTED.into() },
            span,
        };
        if self.peek_ident_is("skip") {
            self.bump();
            return Ok(MissedRuns::Skip);
        }
        if !self.peek_ident_is("run") {
            return Err(refuse(self, self.peek_span()));
        }
        self.bump();
        if self.peek_ident_is("once") {
            self.bump();
            return Ok(MissedRuns::RunOnce);
        }
        if !self.peek_ident_is("each") {
            return Err(refuse(self, self.peek_span()));
        }
        self.bump();
        self.expect(TokKind::Comma, "`,` after `run each`, as in `run each, up to 7`")?;
        for word in ["up", "to"] {
            if !self.peek_ident_is(word) {
                return Err(refuse(self, self.peek_span()));
            }
            self.bump();
        }
        let up_to = self.parse_policy_count("the most missed runs to fire, as in `run each, up to 7`")?;
        if up_to == 0 {
            return Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken { got: "`up to 0`".into(), expected: "at least 1; write `missed: skip` to fire none".into() },
                span: self.prev_span(),
            });
        }
        Ok(MissedRuns::RunEach { up_to })
    }

    /// A count from 0 up, as `retries:` and `up to` take.
    fn parse_policy_count(&mut self, expected: &str) -> Result<u32, ParseError> {
        match self.peek().clone() {
            TokKind::Int(n) if (0..=u32::MAX as i64).contains(&n) => {
                self.bump();
                Ok(n as u32)
            }
            other => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken { got: describe_token(&other), expected: expected.into() },
                span: self.peek_span(),
            }),
        }
    }
}
