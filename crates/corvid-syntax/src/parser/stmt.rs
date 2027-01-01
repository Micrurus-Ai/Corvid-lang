//! Statement + block parsing.
//!
//! Covers `parse_indented_block` (the `Indent … Dedent` block
//! shape used by every body — agent/prompt/eval/if/for) plus each
//! individual statement parser: return, yield, if, for, approve,
//! break/continue/pass, assign-or-expr, and bare-expr statements.
//!
//! Extracted from `parser.rs` as part of Phase 20i responsibility
//! decomposition. All methods operate on `Parser<'a>` state via
//! an additional `impl<'a> Parser<'a>` block.

use super::Parser;
use crate::errors::{ParseError, ParseErrorKind};
use crate::token::TokKind;
use corvid_ast::{BinaryOp, Block, Expr, Ident, Span, Stmt};

impl<'a> Parser<'a> {
    // ------------------------------------------------------------
    // Block parsing.
    // ------------------------------------------------------------

    /// Expect `Indent`, then 1+ statements, then `Dedent`.
    pub(super) fn parse_indented_block(&mut self) -> Result<Block, ParseError> {
        let start_span = self.peek_span();
        if !matches!(self.peek(), TokKind::Indent) {
            return Err(ParseError {
                kind: ParseErrorKind::ExpectedBlock,
                span: start_span,
            });
        }
        self.bump(); // consume Indent
        self.parse_block_after_indent(start_span)
    }

    /// The statements of a block whose `Indent` is already consumed, up to
    /// and including its `Dedent`. A declaration that reads a line of its
    /// own first (an action's `assistants:` line) continues here.
    pub(super) fn parse_block_after_indent(&mut self, start_span: Span) -> Result<Block, ParseError> {
        let mut stmts = Vec::new();
        while !matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
            // A line indented further than the one above it, where no
            // block starts. Say so once, and read its lines as part of
            // this block, so nothing after it is reported for it.
            if matches!(self.peek(), TokKind::Indent) {
                let span = self.peek_span();
                self.errors.push(ParseError { kind: ParseErrorKind::UnexpectedIndent, span });
                self.bump();
                stmts.extend(self.parse_block_after_indent(span)?.stmts);
                continue;
            }
            match self.parse_stmt() {
                Ok(s) => stmts.push(s),
                Err(e) => {
                    self.errors.push(e);
                    self.sync_to_statement_boundary();
                }
            }
        }
        let end_span = self.peek_span();
        if matches!(self.peek(), TokKind::Dedent) {
            self.bump();
        }

        if stmts.is_empty() {
            self.errors.push(ParseError {
                kind: ParseErrorKind::EmptyBlock,
                span: start_span,
            });
        }

        Ok(Block {
            stmts,
            span: start_span.merge(end_span),
        })
    }

    // ------------------------------------------------------------
    // Statement parsing.
    // ------------------------------------------------------------

    /// Whether the line binds a local named for a reserved word: the word,
    /// then `=`, or `:` and a type's name. No statement starts that way,
    /// so the word is read as the name and reported where it is read.
    fn at_statement_word_as_a_locals_name(&self) -> bool {
        self.peek().keyword_text().is_some()
            && match self.peek_ahead(1) {
                TokKind::Assign => true,
                TokKind::Colon => matches!(self.peek_ahead(2), TokKind::Ident(_)),
                _ => false,
            }
    }

    pub(super) fn parse_stmt(&mut self) -> Result<Stmt, ParseError> {
        // Skip stray newlines (blank lines inside blocks).
        while matches!(self.peek(), TokKind::Newline) {
            self.bump();
        }

        if let TokKind::Ident(word) = self.peek() {
            if let Some(write) = crate::another_language::statement(word, self.peek_ahead(1)) {
                let (wrote, span) = (format!("`{word}`"), self.peek_span());
                let reads_on = matches!(word.as_str(), "let" | "const" | "var" | "val" | "final" | "auto");
                let told = crate::another_language::told(&wrote, write, span);
                if !reads_on {
                    return Err(told);
                }
                // Said once, and the rest of the line read as it is meant.
                self.errors.push(told);
                self.bump();
            }
        }

        match self.peek() {
            TokKind::Ident(word) if word == "browser"
                && matches!(self.peek_ahead(1), TokKind::Ident(next) if next == "state") =>
            {
                self.parse_browser_state()
            }
            // A word that starts a statement, written as a local's name
            // (`if = 3`, `for: Int = 3`): no statement reads so, and it is
            // told it is reserved as any other reserved word is.
            _ if self.at_statement_word_as_a_locals_name() => self.parse_assign_or_expr_stmt(),
            TokKind::KwReturn => self.parse_return_stmt(),
            TokKind::KwYield => self.parse_yield_stmt(),
            TokKind::KwIf => self.parse_if_stmt(),
            TokKind::KwFor => self.parse_for_stmt(),
            TokKind::KwWhile => self.parse_while_stmt(),
            TokKind::KwApprove => self.parse_approve_stmt(),
            TokKind::KwBreak => self.parse_loop_flow_stmt(),
            TokKind::KwContinue => self.parse_loop_flow_stmt(),
            TokKind::KwPass => self.parse_loop_flow_stmt(),
            // `parallel:` (46e) — contextual keyword: only when the
            // ident is immediately followed by `:` then a newline
            // (an annotated assignment has a TYPE after the colon).
            TokKind::Ident(name)
                if name == "parallel"
                    && matches!(
                        self.tokens.get(self.pos + 1).map(|t| &t.kind),
                        Some(TokKind::Colon)
                    )
                    && matches!(
                        self.tokens.get(self.pos + 2).map(|t| &t.kind),
                        Some(TokKind::Newline)
                    ) =>
            {
                self.parse_parallel_stmt()
            }
            // `atomic:` (B09 P7a) — contextual in the same way.
            TokKind::Ident(name)
                if name == "atomic"
                    && matches!(self.tokens.get(self.pos + 1).map(|t| &t.kind), Some(TokKind::Colon))
                    && matches!(self.tokens.get(self.pos + 2).map(|t| &t.kind), Some(TokKind::Newline)) =>
            {
                self.parse_atomic_stmt()
            }
            TokKind::Ident(_) => self.parse_assign_or_expr_stmt(),
            // A reserved word as a local's name (`tool = 1`): a binding,
            // as a name there is, and reported where the name is read.
            _ if self.at_reserved_word_as_name() => self.parse_assign_or_expr_stmt(),
            _ => self.parse_expr_stmt(),
        }
    }

    fn parse_browser_state(&mut self) -> Result<Stmt, ParseError> {
        let start = self.bump().span;
        self.bump(); // state
        let (binding, binding_span) = self.expect_ident()?;
        self.expect(TokKind::Assign, "= before the initial record")?;
        let initial = self.parse_expr()?;
        let span = start.merge(initial.span());
        self.expect_newline()?;

        // Import only in the consuming module. The record itself stays UI-independent.
        let constructor = format!("__browser_record_{}", start.start);
        let import = format!("import \"std:ui\" as {constructor}_ui use browser_record as {constructor}\n");
        let mut tokens = crate::lex(&import).expect("valid browser state import");
        for (index, token) in tokens.iter_mut().enumerate() {
            token.span = start.expanded(index);
        }
        self.generated.push(Parser::new(&tokens).parse_decl()?);
        let fields = super::authoring::call("__browser_fields", vec![initial], start.expanded(20));
        let value = super::authoring::call(&constructor, vec![fields], start.expanded(21));
        Ok(Stmt::Let {
            name: Ident::new(binding, binding_span), ty: None, value, span,
        })
    }

    fn parse_return_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.peek_span();
        self.bump(); // return
        // `return status 422 <page>`: `status` is read as the refusal's
        // word only straight after `return` and before a whole number, so
        // `return status` and `return status(booking)` keep their meaning.
        let status = match (self.peek(), self.peek_ahead(1)) {
            (TokKind::Ident(word), TokKind::Int(code)) if word == "status" => {
                let code = *code;
                let word_span = self.peek_span();
                self.bump(); // status
                let number_span = self.peek_span();
                self.bump(); // the number
                // Said once, and the line still read as a return, so the
                // rest of the block is checked and nothing else is blamed.
                if matches!(self.peek(), TokKind::Newline | TokKind::Eof) {
                    self.errors.push(ParseError {
                        kind: ParseErrorKind::RefusalWithoutPage { code },
                        span: word_span.merge(number_span),
                    });
                }
                Some(corvid_ast::ReturnStatus { code, span: word_span.merge(number_span) })
            }
            _ => None,
        };
        let value = if matches!(self.peek(), TokKind::Newline | TokKind::Eof) {
            None
        } else {
            Some(self.parse_value_line()?)
        };
        let end = self.peek_span();
        self.expect_newline()?;
        Ok(Stmt::Return {
            value,
            status,
            span: start.merge(end),
        })
    }

    fn parse_yield_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.peek_span();
        self.bump(); // yield
        let value = self.parse_value_line()?;
        let end = value.span();
        self.expect_newline()?;
        Ok(Stmt::Yield {
            value,
            span: start.merge(end),
        })
    }

    /// `parallel:` block (slice 46e) — contextual keyword; arms are
    /// `name = call(...)` lines. At least two arms.
    fn parse_parallel_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.peek_span();
        self.bump(); // parallel (contextual ident)
        self.expect(TokKind::Colon, "`:` after `parallel`")?;
        self.expect_newline()?;
        if !matches!(self.peek(), TokKind::Indent) {
            return Err(ParseError {
                kind: ParseErrorKind::ExpectedBlock,
                span: self.peek_span(),
            });
        }
        self.bump(); // Indent
        let mut arms = Vec::new();
        while !matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
            self.skip_newlines();
            if matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
                break;
            }
            let arm_start = self.peek_span();
            let (name, name_span) = self.expect_ident()?;
            self.expect(TokKind::Assign, "`=` in a parallel arm (`name = call(...)`)")?;
            let call = self.parse_expr()?;
            let end = call.span();
            self.expect_newline()?;
            arms.push(corvid_ast::ParallelArm {
                name: Ident::new(name, name_span),
                call,
                span: arm_start.merge(end),
            });
        }
        let end = self.peek_span();
        if matches!(self.peek(), TokKind::Dedent) {
            self.bump();
        }
        if arms.len() < 2 {
            return Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: format!("a `parallel:` block with {} arm(s)", arms.len()),
                    expected: "at least two `name = call(...)` arms (a single call needs no block)".into(),
                },
                span: start.merge(end),
            });
        }
        Ok(Stmt::Parallel {
            arms,
            span: start.merge(end),
        })
    }

    fn parse_if_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.peek_span();
        self.bump(); // `if` (or `elif` in the chained form)
        let cond = self.parse_expr()?;
        self.expect(TokKind::Colon, "`:` after `if` condition")?;
        self.expect_newline()?;
        let then_block = self.parse_indented_block()?;
        // `elif` (slice 45q): Python's chained-condition form.
        // Desugars in the parser to `else:` holding a nested `if`,
        // so no downstream stage knows `elif` exists.
        let else_block = if matches!(self.peek(), TokKind::KwElif) {
            let nested = self.parse_if_stmt()?;
            let span = nested.span();
            Some(corvid_ast::Block {
                stmts: vec![nested],
                span,
            })
        } else if matches!(self.peek(), TokKind::KwElse) && matches!(self.peek_ahead(1), TokKind::KwIf) {
            // `else if`, as many languages write it: told once, and read
            // as the `elif` it means, so nothing after it is reported.
            let start = self.peek_span();
            self.bump(); // `else`
            self.errors.push(ParseError {
                kind: ParseErrorKind::UnexpectedToken { got: "`else if`".into(), expected: "`elif`, which is how Corvid writes it".into() },
                span: start.merge(self.peek_span()),
            });
            let nested = self.parse_if_stmt()?;
            let span = nested.span();
            Some(corvid_ast::Block { stmts: vec![nested], span })
        } else if matches!(self.peek(), TokKind::KwElse) {
            self.bump();
            self.expect(TokKind::Colon, "`:` after `else`")?;
            self.expect_newline()?;
            Some(self.parse_indented_block()?)
        } else {
            None
        };
        let end = else_block
            .as_ref()
            .map(|b| b.span)
            .unwrap_or(then_block.span);
        Ok(Stmt::If {
            cond,
            then_block,
            else_block,
            span: start.merge(end),
        })
    }

    fn parse_for_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.peek_span();
        self.bump(); // for
        if matches!(self.peek(), TokKind::LParen) {
            return Err(crate::another_language::told("brackets around what a `for` goes through", "`for n in [1, 2]:`", self.peek_span()));
        }
        let (var_name, var_span) = self.expect_ident()?;
        if matches!(self.peek(), TokKind::Comma) {
            return Err(crate::another_language::told("two names in a `for`", "`for i in range(0, xs.length()):` counts, and `xs[i]` is the item", self.peek_span()));
        }
        self.expect(TokKind::KwIn, "`in` in `for` loop")?;
        let iter = self.parse_expr()?;
        self.expect(TokKind::Colon, "`:` after `for` clause")?;
        self.expect_newline()?;
        let body = self.parse_indented_block()?;
        let end = body.span;
        Ok(Stmt::For {
            var: Ident::new(var_name, var_span),
            iter,
            body,
            span: start.merge(end),
        })
    }

    fn parse_approve_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.peek_span();
        self.bump(); // approve
        let action = self.parse_expr()?;
        let mut end = action.span();
        // `approve Action(...) by "finance"`: the role that decides this
        // step. `by` is an ordinary name everywhere else.
        let by = if matches!(self.peek(), TokKind::Ident(word) if word == "by") {
            self.bump();
            match self.peek().clone() {
                TokKind::StringLit(role) if !role.trim().is_empty() => {
                    end = self.peek_span();
                    self.bump();
                    Some(role)
                }
                other => {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: super::describe_token(&other),
                            expected: "the role that decides this step, in quotes, after `by`: `by \"finance\"`".into(),
                        },
                        span: self.peek_span(),
                    });
                }
            }
        } else {
            None
        };
        self.expect_newline()?;
        Ok(Stmt::Approve {
            action,
            by,
            span: start.merge(end),
        })
    }

    /// `while cond:` — conditional loop (slice 45k).
    /// `atomic:` followed by an indented block of statements.
    fn parse_atomic_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.peek_span();
        self.bump(); // atomic (contextual ident)
        self.expect(TokKind::Colon, "`:` after `atomic`")?;
        self.expect_newline()?;
        let body = self.parse_indented_block()?;
        let end = body.span;
        Ok(Stmt::Atomic { body, span: start.merge(end) })
    }

    fn parse_while_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.peek_span();
        self.bump(); // while
        let cond = self.parse_expr()?;
        self.expect(TokKind::Colon, "`:` after `while` condition")?;
        self.expect_newline()?;
        let body = self.parse_indented_block()?;
        let end = body.span;
        Ok(Stmt::While {
            cond,
            body,
            span: start.merge(end),
        })
    }

    /// `break`, `continue`, and `pass` — single keyword + newline,
    /// each a real AST variant (promoted from the former
    /// sentinel-`Ident` encoding in slice 45k).
    fn parse_loop_flow_stmt(&mut self) -> Result<Stmt, ParseError> {
        let span = self.peek_span();
        let kw = self.peek().clone();
        self.bump();
        self.expect_newline()?;
        Ok(match kw {
            TokKind::KwBreak => Stmt::Break { span },
            TokKind::KwContinue => Stmt::Continue { span },
            TokKind::KwPass => Stmt::Pass { span },
            _ => unreachable!("dispatched on break/continue/pass only"),
        })
    }

    /// `IDENT '=' expr NEWLINE` is an assignment and
    /// `IDENT ':' type_ref '=' expr NEWLINE` is an annotated
    /// assignment — the same `name: Type` shape fields, params, and
    /// effect dimensions use. Anything else is an expression
    /// statement.
    fn parse_assign_or_expr_stmt(&mut self) -> Result<Stmt, ParseError> {
        // Peek two ahead: IDENT then `=` ? → assignment.
        let at_name = matches!(self.peek(), TokKind::Ident(_)) || self.at_reserved_word_as_name();
        if at_name
            && matches!(
                self.tokens.get(self.pos + 1).map(|t| &t.kind),
                Some(TokKind::Assign)
            )
        {
            let start = self.peek_span();
            let (name, name_span) = self.expect_ident()?;
            self.bump(); // =
            let value = self.parse_value_line()?;
            let end = value.span();
            self.expect_newline()?;
            return Ok(Stmt::Let {
                name: Ident::new(name, name_span),
                ty: None,
                value,
                span: start.merge(end),
            });
        }
        // IDENT then `:` (but not `::`) ? → annotated assignment.
        // The double-colon exclusion matters: path-call expression
        // statements (`Weak::upgrade(w)`) begin `IDENT ':' ':'`, so
        // the annotation lookahead must require exactly one colon.
        if at_name
            && matches!(
                self.tokens.get(self.pos + 1).map(|t| &t.kind),
                Some(TokKind::Colon)
            )
            && !matches!(
                self.tokens.get(self.pos + 2).map(|t| &t.kind),
                Some(TokKind::Colon | TokKind::Newline)
            )
        {
            let start = self.peek_span();
            let (name, name_span) = self.expect_ident()?;
            self.bump(); // :
            let ty = self.parse_type_ref()?;
            self.expect(
                TokKind::Assign,
                "`=` after the type annotation in an annotated assignment",
            )?;
            let value = self.parse_value_line()?;
            let end = value.span();
            self.expect_newline()?;
            return Ok(Stmt::Let {
                name: Ident::new(name, name_span),
                ty: Some(ty),
                value,
                span: start.merge(end),
            });
        }
        self.parse_expr_stmt()
    }

    fn parse_expr_stmt(&mut self) -> Result<Stmt, ParseError> {
        let expr = self.parse_value_line()?;

        // Destructuring binding (slice 45n): a struct literal
        // followed by `=` is a PATTERN — `Decision { refund, .. } =
        // compute()`. Reinterpret the parsed literal; only bare
        // names, `field: name` renames, and `..` survive the
        // conversion (anything refutable belongs in `match`).
        if matches!(self.peek(), TokKind::Assign) {
            if let Expr::StructLiteral { .. } = &expr {
                self.bump(); // =
                let pattern = struct_literal_to_pattern(expr)?;
                let value = self.parse_expr()?;
                let end = value.span();
                self.expect_newline()?;
                let span = pattern.span().merge(end);
                return Ok(Stmt::Destructure {
                    pattern,
                    value,
                    span,
                });
            }
        }

        // Slice 45b — place assignment. If the parsed expression is
        // followed by `=` or a compound-assignment operator, it is an
        // assignment target rather than an expression statement.
        let op = match self.peek() {
            TokKind::Assign => Some(None),
            TokKind::PlusEq => Some(Some(BinaryOp::Add)),
            TokKind::MinusEq => Some(Some(BinaryOp::Sub)),
            TokKind::StarEq => Some(Some(BinaryOp::Mul)),
            TokKind::SlashEq => Some(Some(BinaryOp::Div)),
            TokKind::PercentEq => Some(Some(BinaryOp::Mod)),
            _ => None,
        };
        if let Some(op) = op {
            if !is_assignable_place(&expr) {
                return Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: "an assignment to a non-place expression".into(),
                        expected: "an assignable place: a variable, a field access \
                                   (`x.field`), or an index (`xs[i]`)"
                            .into(),
                    },
                    span: expr.span(),
                });
            }
            let start = expr.span();
            self.bump(); // the assignment operator
            let value = self.parse_expr()?;
            let end = value.span();
            self.expect_newline()?;
            return Ok(Stmt::Assign {
                target: expr,
                op,
                value,
                span: start.merge(end),
            });
        }

        let span = expr.span();
        self.expect_newline()?;
        Ok(Stmt::Expr { expr, span })
    }
}

/// An assignable place is a variable, a field access, or an index
/// expression. Anything else (calls, literals, `?`-propagation, …)
/// cannot be assigned through.
/// Convert a parsed struct literal into an irrefutable
/// destructuring pattern (slice 45n). Shorthand fields bind the
/// field name; `field: name` renames; `..` marks the rest. Any
/// other field value or a `..base` spread is a parse error here —
/// refutable destructuring belongs in `match`.
fn struct_literal_to_pattern(expr: Expr) -> Result<corvid_ast::Pattern, ParseError> {
    use corvid_ast::{FieldPattern, Pattern};
    let Expr::StructLiteral {
        name,
        fields,
        spread,
        rest,
        span,
    } = expr
    else {
        unreachable!("caller matched StructLiteral");
    };
    if let Some(spread) = spread {
        return Err(ParseError {
            kind: ParseErrorKind::UnexpectedToken {
                got: "`..base` spread in a destructuring pattern".into(),
                expected: "a bare `..` (destructuring ignores remaining fields; it cannot source them)"
                    .into(),
            },
            span: spread.span(),
        });
    }
    let mut out = Vec::with_capacity(fields.len());
    for f in fields {
        let sub = match f.value {
            None => None, // shorthand binds the field name
            Some(Expr::Ident { name: bind, span }) => Some(Pattern::Name {
                name: bind,
                module: None,
                span,
            }),
            Some(other) => {
                return Err(ParseError {
                    kind: ParseErrorKind::UnexpectedToken {
                        got: "an expression in a destructuring field".into(),
                        expected: "a bare binding name (`field: new_name`) — refutable patterns belong in `match`"
                            .into(),
                    },
                    span: other.span(),
                });
            }
        };
        out.push(FieldPattern {
            name: f.name,
            pattern: sub,
            span: f.span,
        });
    }
    Ok(Pattern::Record {
        name,
        fields: out,
        rest,
        span,
    })
}

fn is_assignable_place(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Ident { .. } | Expr::FieldAccess { .. } | Expr::Index { .. }
    )
}
