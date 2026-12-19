//! A standalone match whose arms all return is a return of the chosen
//! value. Use the existing pattern scopes and coverage check, including
//! for local bindings. No statement in an unchosen arm runs.
use super::Parser;
use crate::errors::{ParseError, ParseErrorKind};
use crate::token::TokKind;
use corvid_ast::{Block, Expr, Literal, MatchArm, Pattern, Span, Stmt};

fn needs_return(span: Span) -> ParseError {
    ParseError {
        span,
        kind: ParseErrorKind::UnexpectedToken {
            got: "a match arm that cannot give its result here".into(),
            expected:
                "a return on every path of each arm. Move other work to a separate calculation"
                    .into(),
        },
    }
}

impl Parser<'_> {
    pub(in crate::parser) fn standalone_match(&mut self) -> Result<Stmt, ParseError> {
        let expr = self.parse_match(true)?;
        self.expect_newline()?;
        let Expr::Match { ref arms, span, .. } = expr else {
            unreachable!()
        };
        if !arms
            .iter()
            .any(|arm| arm.origin == corvid_ast::ArmOrigin::Returning)
        {
            return Ok(Stmt::Expr { expr, span });
        }
        if let Some(other) = arms
            .iter()
            .find(|arm| arm.origin != corvid_ast::ArmOrigin::Returning)
        {
            return Err(needs_return(other.span));
        }
        Ok(Stmt::Return {
            value: Some(expr),
            span,
        })
    }

    pub(super) fn arm_result(&mut self) -> Result<Expr, ParseError> {
        let block = if matches!(self.peek(), TokKind::Newline) {
            self.bump();
            self.parse_indented_block()?
        } else {
            let stmt = self.parse_stmt()?;
            Block {
                span: stmt.span(),
                stmts: vec![stmt],
            }
        };
        result(block)
    }
}

/// A local binds its initializer once, with the remaining statements in
/// scope. An if without an else can use the remaining statements as its
/// false path only when the true path returns. Never duplicate the tail.
fn result(block: Block) -> Result<Expr, ParseError> {
    let mut tail = None;
    for stmt in block.stmts.into_iter().rev() {
        let span = stmt.span();
        tail = Some(match stmt {
            Stmt::Return {
                value: Some(value), ..
            } if tail.is_none() && simple(&value) => value,
            Stmt::Let {
                name,
                ty: None,
                value,
                ..
            } if simple(&value) => {
                let body: Expr = tail.ok_or_else(|| needs_return(span))?;
                let binding = name.span;
                let pattern = Pattern::At {
                    name,
                    inner: Box::new(Pattern::Wildcard { span: binding }),
                    span: binding,
                };
                Expr::Match {
                    scrutinee: Box::new(value),
                    arms: vec![MatchArm {
                        pattern,
                        guard: None,
                        body,
                        span,
                        origin: corvid_ast::ArmOrigin::BlockStep,
                    }],
                    from_if_else: false,
                    span: span.expanded(1),
                }
            }
            Stmt::If {
                cond,
                then_block,
                else_block,
                ..
            } if simple(&cond) => {
                let otherwise = match (else_block, tail) {
                    (Some(other), None) => result(other)?,
                    (None, Some(rest)) => rest,
                    _ => return Err(needs_return(span)),
                };
                let arm = |flag, body: Expr| MatchArm {
                    pattern: Pattern::Literal {
                        value: Literal::Bool(flag),
                        span: cond.span(),
                    },
                    guard: None,
                    span: body.span(),
                    body,
                    origin: corvid_ast::ArmOrigin::BlockStep,
                };
                let arms = vec![arm(true, result(then_block)?), arm(false, otherwise)];
                Expr::Match {
                    scrutinee: Box::new(cond),
                    arms,
                    from_if_else: false,
                    span,
                }
            }
            _ => return Err(needs_return(span)),
        });
    }
    tail.ok_or_else(|| needs_return(block.span))
}

// A lifted block cannot yet transfer effects or an early error to its
// caller. Keep the draft limited to simple, side-effect-free operands.
fn simple(expr: &Expr) -> bool {
    match expr {
        Expr::Ident { .. } | Expr::Literal { .. } => true,
        Expr::BinOp { left, right, .. } => simple(left) && simple(right),
        Expr::UnOp { operand, .. } => simple(operand),
        _ => false,
    }
}
