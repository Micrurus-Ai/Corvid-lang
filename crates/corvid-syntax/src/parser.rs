//! Parser for Corvid expressions.
//!
//! Parser implementation for expressions, statements, and declarations.
//!
//! Technique: recursive descent for structural rules + Pratt-style
//! precedence climbing for binary operators.

use crate::errors::{ParseError, ParseErrorKind};
use crate::token::{TokKind, Token};
use corvid_ast::{Block, Decl, Expr, File, Span, Stmt};

#[derive(Debug, Clone, PartialEq)]
pub enum ReplItem {
    Decl(Decl),
    Stmt(Stmt),
    Expr(Expr),
}

/// Parse a full expression from a token stream.
///
/// The token stream is typically produced by [`crate::lex`]. Structural
/// tokens (`Newline`, `Indent`, `Dedent`, `Eof`) terminate the expression
/// — the parser stops before them and leaves them for the caller.
pub fn parse_expr(tokens: &[Token]) -> Result<Expr, ParseError> {
    let mut p = Parser::new(tokens);
    let expr = p.parse_value_line()?;
    Ok(expr)
}

/// Parse a full `.cor` file into a `File` AST.
///
/// Errors are collected — a broken declaration reports an error and the
/// parser recovers to the next top-level keyword before continuing.
pub fn parse_file(tokens: &[Token]) -> (File, Vec<ParseError>) {
    let mut p = Parser::new(tokens);
    let file = p.parse_file_inner();
    (file, p.errors)
}

/// Browser callbacks become callable exports when compiling the events module.
pub fn parse_browser_exports(tokens: &[Token]) -> (File, Vec<ParseError>) {
    let mut parser = Parser::new(tokens);
    parser.emit_browser_exports = true;
    let file = parser.parse_file_inner();
    (file, parser.errors)
}

/// Parse a single REPL turn as either a declaration, a statement, or
/// an expression. Classification uses first-token lookahead so errors
/// stay local and predictable.
pub fn parse_repl_input(tokens: &[Token]) -> Result<ReplItem, Vec<ParseError>> {
    let mut p = Parser::new(tokens);
    p.skip_newlines();
    let item = match p.parse_repl_item() {
        Ok(item) => item,
        Err(err) => return Err(vec![err]),
    };
    p.skip_newlines();
    if !matches!(p.peek(), TokKind::Eof) {
        p.errors.push(ParseError {
            kind: ParseErrorKind::UnexpectedToken {
                got: describe_token(p.peek()),
                expected: "end of input".into(),
            },
            span: p.peek_span(),
        });
    }
    if p.errors.is_empty() {
        Ok(item)
    } else {
        Err(p.errors)
    }
}

/// Parse a top-level block (expects `Indent`, statements, `Dedent`).
///
/// Returns a `Block` plus any errors encountered. Errors are collected:
/// parsing does not stop at the first problem.
pub fn parse_block(tokens: &[Token]) -> (Block, Vec<ParseError>) {
    let mut p = Parser::new(tokens);
    let mut errors = Vec::new();
    match p.parse_indented_block() {
        Ok(block) => {
            errors.extend(p.errors);
            (block, errors)
        }
        Err(e) => {
            errors.push(e);
            errors.extend(p.errors);
            (
                Block {
                    stmts: Vec::new(),
                    span: Span::new(0, 0),
                },
                errors,
            )
        }
    }
}

struct RowBinding {
    name: String,
    live: Option<(Expr, Expr)>,
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    /// Errors collected during statement/block parsing. Expression-level
    /// errors are fatal and returned via `Result`.
    errors: Vec<ParseError>,
    /// Set when a block-shaped expression (`match ...: INDENT arms
    /// DEDENT`) just closed — the enclosing statement's
    /// `expect_newline` accepts the block end as its terminator.
    /// Cleared by every `bump`, so the credit only survives when the
    /// block expression IS the end of the statement.
    block_expr_terminated: bool,
    /// What an arrow means at the top level of the expression being
    /// parsed, where it is not free to start a lambda (see
    /// [`LambdaStop`]). Inside any brackets it is free again: `bump`
    /// sets this aside at an opening bracket and restores it at the
    /// closing one.
    lambda_stop: Option<LambdaStop>,
    lambda_stop_outside: Vec<Option<LambdaStop>>,
    row_bindings: Vec<RowBinding>,
    generated: Vec<Decl>,
    components: Vec<Component>,
    browser_callbacks: Vec<Span>,
    emit_browser_exports: bool,
}

/// Where a lambda written without a keyword (`x -> x + 1`) cannot start,
/// because an arrow there already means something.
#[derive(Debug, Clone, Copy)]
enum LambdaStop {
    /// In a `match` arm's guard the arrow ends the guard: `Low if ready
    /// -> 1` is the guard `ready` and the result `1`.
    ArrowEndsGuard,
    /// A lambda here reads two ways (`Low -> x -> x + 1`), so it must be
    /// parenthesised. The text names the place.
    NeedsParentheses(&'static str),
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self {
            tokens,
            pos: 0,
            errors: Vec::new(),
            block_expr_terminated: false,
            lambda_stop: None,
            lambda_stop_outside: Vec::new(),
            row_bindings: Vec::new(),
            generated: Vec::new(),
            components: Vec::new(),
            browser_callbacks: Vec::new(),
            emit_browser_exports: false,
        }
    }

    /// Peek at the next token without consuming.
    /// Lookahead by `n` tokens without consuming (0 == peek()).
    fn peek_ahead(&self, n: usize) -> &TokKind {
        self.tokens
            .get(self.pos + n)
            .map(|t| &t.kind)
            .unwrap_or(&TokKind::Eof)
    }

    fn peek(&self) -> &TokKind {
        self.tokens
            .get(self.pos)
            .map(|t| &t.kind)
            .unwrap_or(&TokKind::Eof)
    }

    /// Current token's span (or a zero-width span at EOF).
    fn peek_span(&self) -> Span {
        self.tokens
            .get(self.pos)
            .map(|t| t.span)
            .unwrap_or(Span::new(0, 0))
    }

    fn prev_span(&self) -> Span {
        self.pos
            .checked_sub(1)
            .and_then(|idx| self.tokens.get(idx))
            .map(|t| t.span)
            .unwrap_or(Span::new(0, 0))
    }

    /// Consume the next token.
    fn bump(&mut self) -> &'a Token {
        let tok = &self.tokens[self.pos];
        self.pos += 1;
        self.block_expr_terminated = false;
        match tok.kind {
            TokKind::LParen | TokKind::LBracket | TokKind::LBrace => {
                let outside = self.lambda_stop.take();
                self.lambda_stop_outside.push(outside);
            }
            TokKind::RParen | TokKind::RBracket | TokKind::RBrace => {
                if let Some(outside) = self.lambda_stop_outside.pop() {
                    self.lambda_stop = outside;
                }
            }
            _ => {}
        }
        tok
    }

    /// Parse an expression at whose top level an arrow is not free to
    /// start a lambda.
    fn parse_expr_with_lambda_stop(&mut self, stop: LambdaStop) -> Result<Expr, ParseError> {
        let before = self.lambda_stop.replace(stop);
        let parsed = self.parse_expr();
        self.lambda_stop = before;
        parsed
    }

    fn expect_ident(&mut self) -> Result<(String, Span), ParseError> {
        let span = self.peek_span();
        match self.peek().clone() {
            TokKind::Ident(name) => {
                self.bump();
                Ok((name, span))
            }
            other => {
                // A keyword where a name goes is the usual cause: say the
                // word is reserved, and read on with it as the name where
                // the line reads as one.
                if let Some(named) = self.reserved_word_as_name() {
                    return Ok(named);
                }
                Err(ParseError {
                    kind: match other.keyword_text() {
                        Some(word) => ParseErrorKind::ReservedWordAsName { word },
                        None => ParseErrorKind::UnexpectedToken { got: describe_token(&other), expected: "a name".into() },
                    },
                    span,
                })
            }
        }
    }

    /// Whether the next token is a reserved word written as a name: a
    /// keyword, with what follows a name after it (`tool: String`,
    /// `tool,`, `tool = 1`, `tool.len()`). A keyword followed by another
    /// word or a literal (`if ready`, `return 1`) is not read as a name.
    fn at_reserved_word_as_name(&self) -> bool {
        if self.peek().keyword_text().is_none() {
            return false;
        }
        let next = self.peek_ahead(1);
        match next {
            TokKind::Ident(_) | TokKind::Int(_) | TokKind::Float { .. } | TokKind::StringLit(_) => false,
            // `for tool in tools`: the one keyword that follows a name.
            TokKind::KwIn => true,
            _ => next.keyword_text().is_none(),
        }
    }

    /// A reserved word written where a name goes: report it once, here,
    /// and read it as the name, so the declaration around it is read whole
    /// and nothing else is reported for this one mistake. `None`, with
    /// nothing consumed or reported, when the next token is not one (see
    /// [`Self::at_reserved_word_as_name`]).
    fn reserved_word_as_name(&mut self) -> Option<(String, Span)> {
        if !self.at_reserved_word_as_name() {
            return None;
        }
        let span = self.peek_span();
        let word = self.peek().keyword_text()?;
        self.errors.push(ParseError { kind: ParseErrorKind::ReservedWordAsName { word }, span });
        self.bump();
        Some((word.to_string(), span))
    }

    fn expect(&mut self, kind: TokKind, description: &str) -> Result<Span, ParseError> {
        let span = self.peek_span();
        if std::mem::discriminant(self.peek()) == std::mem::discriminant(&kind) {
            self.bump();
            Ok(span)
        } else {
            Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(self.peek()),
                    expected: description.into(),
                },
                span,
            })
        }
    }

    /// Skip tokens until we hit the next `Newline`, `Dedent`, or `Eof`.
    /// Used for error recovery — consume the broken statement so parsing
    /// can continue with the next line.
    fn sync_to_statement_boundary(&mut self) {
        while !matches!(
            self.peek(),
            TokKind::Newline | TokKind::Dedent | TokKind::Eof
        ) {
            self.bump();
        }
        // Consume the newline itself if present, so the next statement starts clean.
        if matches!(self.peek(), TokKind::Newline) {
            self.bump();
        }
    }

    fn expect_newline(&mut self) -> Result<(), ParseError> {
        if self.block_expr_terminated {
            self.block_expr_terminated = false;
            if matches!(self.peek(), TokKind::Newline) {
                self.bump();
            }
            return Ok(());
        }
        match self.peek() {
            TokKind::Newline => {
                self.bump();
                Ok(())
            }
            TokKind::Eof | TokKind::Dedent => Ok(()),
            other => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(other),
                    expected: "end of line".into(),
                },
                span: self.peek_span(),
            }),
        }
    }

    // ------------------------------------------------------------
    // File and declaration parsing.
    // ------------------------------------------------------------

    fn parse_file_inner(&mut self) -> File {
        let start_span = self.peek_span();
        let mut decls = Vec::new();

        // Skip any leading newlines (files may start with a blank line).
        self.skip_newlines();

        while !matches!(self.peek(), TokKind::Eof) {
            let started_at = self.pos;
            match self.parse_decl() {
                Ok(d) => decls.push(d),
                Err(e) => {
                    self.errors.push(e);
                    self.sync_to_line_at_depth(0, started_at);
                }
            }
            self.skip_newlines();
        }

        decls.append(&mut self.generated);
        let end_span = self.peek_span();
        File {
            decls,
            span: start_span.merge(end_span),
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek(), TokKind::Newline) {
            self.bump();
        }
    }

    fn parse_repl_item(&mut self) -> Result<ReplItem, ParseError> {
        // The same rule a file's declarations follow, so every declaration
        // a program may hold can be typed at the REPL or played by a tour.
        if self.at_decl_start() {
            return self.parse_decl().map(ReplItem::Decl);
        }

        if self.starts_stmt() {
            return self.parse_stmt().map(ReplItem::Stmt);
        }

        let start = self.pos;
        let expr = self.parse_value_line()?;
        // A record followed by `=` is a destructuring statement,
        // `Point { x, y } = p`: parse it again as the statement a block
        // reads, so the REPL takes every statement a program can hold.
        if matches!(expr, Expr::StructLiteral { .. }) && matches!(self.peek(), TokKind::Assign) {
            self.pos = start;
            return self.parse_stmt().map(ReplItem::Stmt);
        }
        self.expect_newline()?;
        Ok(ReplItem::Expr(expr))
    }

    fn starts_stmt(&self) -> bool {
        match self.peek() {
            TokKind::KwReturn
            | TokKind::KwYield
            | TokKind::KwIf
            | TokKind::KwFor
            | TokKind::KwApprove
            | TokKind::KwBreak
            | TokKind::KwContinue
            | TokKind::KwPass => true,
            TokKind::Ident(_) => matches!(
                self.tokens.get(self.pos + 1).map(|t| &t.kind),
                Some(TokKind::Assign)
            ),
            _ => false,
        }
    }

    /// How many blocks deep the next token is.
    pub(super) fn block_depth(&self) -> usize {
        self.tokens[..self.pos.min(self.tokens.len())].iter().fold(0usize, |depth, token| match token.kind {
            TokKind::Indent => depth + 1,
            TokKind::Dedent => depth.saturating_sub(1),
            _ => depth,
        })
    }

    /// After a parse error in a declaration or an item of a block, skip
    /// the rest of it: to the next line that starts `target` blocks deep,
    /// the end of the block that deep, or the end of the file. A
    /// declaration is at depth 0. `started_at` is where the broken thing
    /// began.
    ///
    /// The rest is found by indentation, never by looking for a word that
    /// can start a declaration. Such a word can be inside the broken
    /// declaration (a role named `agent`, an `@approval` on a route), and
    /// stopping there read the rest of the block as new declarations and
    /// reported each line of it. A declaration that starts with a
    /// contextual word (`traces`, `database`, `table`) was skipped, and
    /// then reported as missing. The lines nested under a broken item are
    /// skipped with it, so they are never read as items themselves.
    pub(super) fn sync_to_line_at_depth(&mut self, target: usize, started_at: usize) {
        let mut depth = self.block_depth();
        // An error found after the broken thing's last line leaves the
        // parser already at the start of the next one: nothing to skip.
        // With no token read yet, one is skipped, so recovery always ends.
        let mut at_line_start = self.pos > started_at
            && self.pos.checked_sub(1).and_then(|before| self.tokens.get(before)).is_some_and(|t| matches!(t.kind, TokKind::Newline | TokKind::Dedent));
        loop {
            let next = self.peek().clone();
            if matches!(next, TokKind::Eof) || (depth <= target && at_line_start && !matches!(next, TokKind::Indent | TokKind::Newline)) {
                return;
            }
            match next {
                TokKind::Indent => depth += 1,
                TokKind::Dedent => depth = depth.saturating_sub(1),
                _ => {}
            }
            at_line_start = matches!(next, TokKind::Newline | TokKind::Dedent);
            self.bump();
        }
    }

    fn peek_ident_is(&self, expected: &str) -> bool {
        matches!(self.peek(), TokKind::Ident(name) if name == expected)
    }

    fn expect_contextual_ident(&mut self, expected: &str) -> Result<Span, ParseError> {
        let span = self.peek_span();
        match self.peek() {
            TokKind::Ident(name) if name == expected => {
                self.bump();
                Ok(span)
            }
            other => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(other),
                    expected: format!("`{expected}`"),
                },
                span,
            }),
        }
    }
}

/// A token as the person who wrote it knows it: by its spelling in the
/// source, never by the parser's own name for it.
pub(crate) fn describe_token(t: &TokKind) -> String {
    match t {
        TokKind::Ident(s) => format!("the name `{s}`"),
        TokKind::Int(n) => format!("the number `{n}`"),
        TokKind::Float { text, .. } => format!("the number `{text}`"),
        TokKind::StringLit(s) => format!("the text `\"{s}\"`"),
        TokKind::Eof => "the end of the file".into(),
        TokKind::Newline => "the end of the line".into(),
        TokKind::Indent => "an indented line".into(),
        TokKind::Dedent => "the end of the block".into(),
        other => match (other.keyword_text(), other.spelling()) {
            (Some(keyword), _) => format!("the keyword `{keyword}`"),
            (None, Some(spelling)) => format!("`{spelling}`"),
            // Every other token is handled above.
            (None, None) => "this".into(),
        },
    }
}

mod authoring;
pub use authoring::{browser_declarations, components, Component};
mod decl;
mod effect_row;
mod expr;
mod literals;
mod live;
mod prompt;
mod match_expr;
mod parallel_for;
mod replay_expr;
mod stmt;
mod types;

#[cfg(test)]
mod tests;
