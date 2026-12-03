//! `schedule` declaration parsing: a cron schedule that calls an agent.

use crate::errors::{ParseError, ParseErrorKind};
use crate::parser::{describe_token, Parser};
use crate::token::TokKind;
use corvid_ast::{Ident, ScheduleDecl};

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
                        expected: "a cron expression string literal".into(),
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
        self.expect_newline()?;
        Ok(ScheduleDecl {
            cron,
            zone,
            target: Ident::new(target, target_span),
            args,
            effect_row,
            span: start.merge(end),
        })
    }
}
