//! Statements — things that execute inside a block but don't produce a value.

use crate::expr::Expr;
use crate::span::{Ident, Span};
use crate::ty::TypeRef;
use serde::{Deserialize, Serialize};

/// A block: a sequence of statements that share a lexical scope.
/// Used for agent bodies, function bodies, and branches of `if`/`for`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

/// Any statement in Corvid source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Stmt {
    /// Variable binding: `order = get_order(id)` or `order: Order = ...`.
    Let {
        name: Ident,
        ty: Option<TypeRef>,
        value: Expr,
        span: Span,
    },

    /// Return from a function/agent: `return decision`. A route that
    /// answers a page can refuse with a status of its own: `return status
    /// 422 "<h1>Choose at most four seats</h1>"` carries `status`.
    Return {
        value: Option<Expr>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<ReturnStatus>,
        span: Span,
    },

    /// Yield one element from a streaming agent body.
    Yield {
        value: Expr,
        span: Span,
    },

    /// Conditional: `if cond: ... else: ...`.
    If {
        cond: Expr,
        then_block: Block,
        else_block: Option<Block>,
        span: Span,
    },

    /// Iteration: `for item in items: ...`.
    For {
        var: Ident,
        iter: Expr,
        body: Block,
        span: Span,
    },

    /// `parallel:` block (slice 46e): two or more named arms whose
    /// calls run CONCURRENTLY; the block joins when all complete.
    /// Effects compose with the parallel operator (cost Sum,
    /// latency Max, trust Max, confidence Min); arm trace buffers
    /// flush in ARM ORDER at the join so replay is deterministic;
    /// the error rule is arm-ordered (first failed arm by index).
    Parallel {
        arms: Vec<crate::stmt::ParallelArm>,
        span: Span,
    },

    /// `atomic:` block (B09 P7a): the table writes in `body` commit
    /// together when the block reaches its end, or are all undone when
    /// it is left through an error. The checker keeps out anything the
    /// database cannot undo (tools, prompts, approvals) and any
    /// `return`, `break` or `continue` that would leave the block.
    Atomic {
        body: crate::stmt::Block,
        span: Span,
    },

    /// Destructuring binding (slice 45n): `Decision { refund,
    /// amount, .. } = compute()`. The pattern must be IRREFUTABLE —
    /// shorthand field bindings, renamed bindings (`field: name`),
    /// and `..` only; literal or nested sub-patterns are rejected
    /// by the checker (use `match` for refutable shapes).
    Destructure {
        pattern: crate::expr::Pattern,
        value: Expr,
        span: Span,
    },

    /// Conditional loop: `while cond:` (slice 45k). The condition
    /// is re-evaluated before every iteration; `break`/`continue`
    /// apply to the innermost enclosing loop of either kind.
    While {
        cond: Expr,
        body: Block,
        span: Span,
    },

    /// `break` — exit the innermost enclosing loop (slice 45k
    /// promoted this from a sentinel-`Ident` encoding to a real
    /// variant).
    Break { span: Span },

    /// `continue` — skip to the next iteration of the innermost
    /// enclosing loop.
    Continue { span: Span },

    /// `pass` — explicit no-op statement.
    Pass { span: Span },

    /// The approval gate — the core of Corvid's safety story.
    ///
    /// `approve Action(...)` must precede any `Irreversible` tool call
    /// in the same block whose signature matches `Action`.
    ///
    /// `approve Action(...) by "finance"` names the role that decides
    /// this step, in place of its entry point's `@approval` role.
    Approve { action: Expr, by: Option<String>, span: Span },

    /// An expression evaluated for its side effects: `issue_refund(...)`.
    Expr { expr: Expr, span: Span },

    /// Assignment through a place: `x.field = v`, `xs[i] = v`, and
    /// compound forms `x += v` / `x.field -= v` (slice 45b).
    ///
    /// `target` is restricted by the parser to an assignable place —
    /// an identifier, a field access, or an index expression. `op` is
    /// `Some` for compound assignment; the operator lives in the AST
    /// rather than being desugared into `target = target op value`,
    /// so an index expression with side effects never evaluates
    /// twice.
    ///
    /// Semantics are reference semantics: structs and lists are
    /// shared heap cells, so mutation through one binding is visible
    /// through every alias (matching the Phase 17 memory model).
    Assign {
        target: Expr,
        op: Option<crate::expr::BinaryOp>,
        value: Expr,
        span: Span,
    },
}

/// The status a page route's `return status 422 <page>` refuses with, as
/// written; the checker holds it to 400 through 499.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReturnStatus {
    pub code: i64,
    pub span: Span,
}

impl ReturnStatus {
    /// The statuses a page may refuse with: a request the application
    /// refuses, never a server error or a move to another page.
    pub const REFUSALS: std::ops::RangeInclusive<i64> = 400..=499;

    /// The status, when it is one a page may refuse with.
    pub fn refusal(&self) -> Option<u16> {
        Self::REFUSALS.contains(&self.code).then_some(self.code as u16)
    }
}

impl Stmt {
    pub fn span(&self) -> Span {
        match self {
            Stmt::Let { span, .. }
            | Stmt::Return { span, .. }
            | Stmt::Yield { span, .. }
            | Stmt::If { span, .. }
            | Stmt::For { span, .. }
            | Stmt::Parallel { span, .. }
            | Stmt::Atomic { span, .. }
            | Stmt::Destructure { span, .. }
            | Stmt::While { span, .. }
            | Stmt::Break { span }
            | Stmt::Continue { span }
            | Stmt::Pass { span }
            | Stmt::Approve { span, .. }
            | Stmt::Expr { span, .. }
            | Stmt::Assign { span, .. } => *span,
        }
    }
}

/// One arm of a `parallel:` block (slice 46e): `name = call(...)`.
/// The right-hand side must be a CALL (checker-enforced) — the
/// concurrent unit is the effectful call; wrap richer logic in an
/// agent and call it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParallelArm {
    pub name: crate::span::Ident,
    pub call: crate::expr::Expr,
    pub span: Span,
}
