//! Expressions — things that produce a value.

use crate::replay_expr::ReplayArm;
use crate::span::{Ident, Span};
use serde::{Deserialize, Serialize};

/// Any expression in Corvid source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Expr {
    /// A constant: `42`, `"hello"`, `true`, `nothing`.
    Literal { value: Literal, span: Span },

    /// A bare identifier: `order`, `ticket`.
    Ident { name: Ident, span: Span },

    /// A call: `f(x, y)` or `StructName(field1, field2)`.
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
        span: Span,
    },

    /// Field access: `ticket.order_id`.
    FieldAccess {
        target: Box<Expr>,
        field: Ident,
        span: Span,
    },

    /// Index access: `items[0]`, `map["key"]`.
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
        span: Span,
    },

    /// Binary operator: `a + b`, `x == y`, `p and q`.
    BinOp {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
        span: Span,
    },

    /// Unary operator: `-x`, `not x`.
    UnOp {
        op: UnaryOp,
        operand: Box<Expr>,
        span: Span,
    },

    /// List literal: `[1, 2, 3]`.
    List { items: Vec<Expr>, span: Span },

    /// Dynamic fan-out (B46): `parallel for doc in docs, at most 8:` and an
    /// indented `body`, one expression evaluated for every item of
    /// `iterable`, at most `limit` at a time. Its value is a `List` of
    /// the bodies' values in the input's order. The body is one
    /// expression so that items running at once share nothing to assign.
    ParallelFor {
        var: Ident,
        iterable: Box<Expr>,
        limit: Box<Expr>,
        body: Box<Expr>,
        span: Span,
    },

    /// `match` expression (slice 45i): scrutinee + one or more
    /// pattern arms. Exhaustiveness is checked by the typechecker
    /// over sum-type variants, Option, Result, and Bool; other
    /// scrutinee types require an irrefutable final arm.
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
        /// The parser also uses a Boolean match for `a if c else b`.
        /// Keep the spelling for diagnostics. Older syntax trees omit it.
        #[serde(default)]
        from_if_else: bool,
        span: Span,
    },

    /// Named struct literal (slice 45n): `Decision { refund: true,
    /// amount }` with optional `..base` update spread (spread must
    /// be last; fields left unnamed come from `base`). A field
    /// without a value is SHORTHAND for `field: field` (binds the
    /// local of the same name). `rest` marks a bare `..` with no
    /// expression — only meaningful when the literal is
    /// reinterpreted as a DESTRUCTURING pattern in statement
    /// position (`Decision { refund, .. } = e`); as an expression
    /// it is rejected by the checker.
    StructLiteral {
        name: Ident,
        fields: Vec<StructLiteralField>,
        spread: Option<Box<Expr>>,
        rest: bool,
        span: Span,
    },

    /// Lambda expression: `fn (x) -> x * 2` (slice 45j). Parameters
    /// may carry optional type annotations (`fn (x: Int) -> x + 1`);
    /// unannotated parameter types come from the expected function
    /// type at the use site. The body is a single expression.
    /// Captured outer locals are snapshotted BY VALUE when the
    /// lambda is evaluated — shared heap cells still share, because
    /// the capture copies the handle, not the cell.
    Lambda {
        params: Vec<LambdaParam>,
        body: Box<Expr>,
        /// Where the lambda says `fn`, the spelling before `x -> ...`:
        /// accepted with a warning for the period `docs/stability.md` gives. `None` otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        deprecated_fn: Option<Span>,
        span: Span,
    },

    /// Map literal `{"a": 1, "b": 2}` (slice 45g). Entries are
    /// (key, value) expression pairs; empty `{}` is a valid empty
    /// map with element types inferred from context or Unknown.
    MapLiteral {
        entries: Vec<(Expr, Expr)>,
        span: Span,
    },

    /// Postfix propagation: `expr?`.
    TryPropagate {
        inner: Box<Expr>,
        span: Span,
    },

    /// Trust boundary (slice 50i): `trusted(expr)` unwraps
    /// `Tainted<T>` to `T` — the single, greppable place a human
    /// asserts an untrusted-derived value has been constrained.
    TrustBoundary { inner: Box<Expr>, span: Span },

    /// Resilience wrapper (slice 50k widened the grammar):
    /// `try expr [timeout <ms>] [on error retry N times backoff linear 100] [else <fallback>]`
    /// — at least one of the clauses must be present. `timeout`
    /// bounds EACH attempt; expiry counts as a retryable error.
    TryRetry {
        body: Box<Expr>,
        /// 0 = no retry clause (timeout-only form).
        attempts: u64,
        backoff: Backoff,
        /// Per-attempt wall-clock bound in milliseconds.
        #[serde(default)]
        timeout_ms: Option<u64>,
        /// `else <fallback>`: the value when the last attempt failed with
        /// an outage (a tool, model, database or provider failure, or the
        /// timeout). A bug or a decision is never caught.
        #[serde(default)]
        fallback: Option<Box<Expr>>,
        /// `else failure -> <fallback>`: the name the fallback reads the
        /// caught failure by, a built-in `Failure`. Bound only inside the
        /// fallback.
        #[serde(default)]
        failure: Option<Ident>,
        span: Span,
    },

    /// Replay block: `replay <trace>: when <pat> -> <expr> else <expr>`.
    /// Ingests a recorded JSONL trace and dispatches to the first
    /// matching arm, falling back to `else_body` when no `when`
    /// pattern matches. See [`crate::replay_expr`] for the arm + pattern
    /// shapes. Resolver + checker slices (21-inv-E-2, -3) refine
    /// the surface AST into a typed, exhaustiveness-checked form.
    Replay {
        trace: Box<Expr>,
        arms: Vec<ReplayArm>,
        else_body: Box<Expr>,
        span: Span,
    },
}

impl Expr {
    /// Recover the initializer of the parser-generated browser state constructor.
    pub fn browser_state_initializer(&self) -> Option<&Expr> {
        let Expr::Call { callee, args, .. } = self else { return None };
        if !matches!(callee.as_ref(), Expr::Ident { name, .. }
            if name.span.expansion.is_some() && name.name.starts_with("__browser_record_")) {
            return None;
        }
        let [Expr::Call { callee, args, .. }] = args.as_slice() else { return None };
        match (callee.as_ref(), args.as_slice()) {
            (Expr::Ident { name, .. }, [initial]) if name.name == "__browser_fields" => Some(initial),
            _ => None,
        }
    }

    pub fn span(&self) -> Span {
        match self {
            Expr::Literal { span, .. }
            | Expr::Ident { span, .. }
            | Expr::Call { span, .. }
            | Expr::FieldAccess { span, .. }
            | Expr::Index { span, .. }
            | Expr::BinOp { span, .. }
            | Expr::UnOp { span, .. }
            | Expr::List { span, .. }
            | Expr::ParallelFor { span, .. }
            | Expr::Match { span, .. }
            | Expr::Lambda { span, .. }
            | Expr::StructLiteral { span, .. }
            | Expr::MapLiteral { span, .. }
            | Expr::TryPropagate { span, .. }
            | Expr::TrustBoundary { span, .. }
            | Expr::TryRetry { span, .. }
            | Expr::Replay { span, .. } => *span,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Backoff {
    Linear(u64),
    Exponential(u64),
}

/// A constant value literal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Literal {
    Int(i64),
    /// A float literal. `text` is the source digits exactly as written
    /// (`2.50`, `-19.99` in a pattern): a literal the checker gives the
    /// type `Decimal` is read from the text, so it keeps every digit
    /// and its scale, which the `f64` cannot.
    Float { value: f64, text: String },
    String(String),
    Bool(bool),
    Nothing,
    /// A duration literal (B06): `30 seconds`, `1.5 hours`. `count` is
    /// the number's source text and `unit` the unit word as written
    /// (`second` or `seconds`); [`duration_unit`] names its unit. The checker reads the exact value; a calendar
    /// unit (`days`) is a compile error there, with its reason.
    Duration { count: String, unit: String },
}

/// The units a duration literal is written in, by plural name: the six
/// fixed-length units first, then the calendar units, which parse so the
/// checker can say why a day is not a fixed length. The fixed units are
/// `corvid_time::TimeUnit`'s names, which a test holds in step.
pub const DURATION_UNITS: [&str; 10] = [
    "nanoseconds",
    "microseconds",
    "milliseconds",
    "seconds",
    "minutes",
    "hours",
    "days",
    "weeks",
    "months",
    "years",
];

/// The plural name of a duration unit word, singular or plural
/// (`second` and `seconds` are both `seconds`).
pub fn duration_unit(word: &str) -> Option<&'static str> {
    DURATION_UNITS
        .into_iter()
        .find(|plural| *plural == word || plural.strip_suffix('s') == Some(word))
}

/// One field of a named struct literal (slice 45n). `value: None`
/// is the shorthand form — `Decision { refund }` reads the local
/// named `refund`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructLiteralField {
    pub name: Ident,
    pub value: Option<Expr>,
    pub span: Span,
}

/// One parameter of a lambda expression (slice 45j).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LambdaParam {
    pub name: Ident,
    /// Optional annotation: `fn (x: Int) -> …`.
    pub ty: Option<crate::ty::TypeRef>,
    pub span: Span,
}

/// Only the two statement forms introduce branch-local scopes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArmOrigin {
    #[default]
    Expression,
    Returning,
    /// A binding or conditional inside a returning arm.
    BlockStep,
}

/// One arm of a `match` expression (slice 45i).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchArm {
    #[serde(default)]
    pub origin: ArmOrigin,
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

/// A `match` pattern (slice 45i).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Pattern {
    /// `_` — matches anything, binds nothing.
    Wildcard { span: Span },
    /// Literal pattern: `0`, `"x"`, `true`, `-3`.
    Literal { value: Literal, span: Span },
    /// A bare name. The RESOLVER disambiguates: if it resolves to a
    /// sum-type unit variant (or builtin `None`), it is a variant
    /// pattern; otherwise it BINDS the scrutinee.
    ///
    /// `module` is the import alias of `lib.Red`: the variant `Red` of a
    /// sum type the module `lib` declares. Such a name is always a
    /// variant, which the checker finds through the module.
    Name {
        name: Ident,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        module: Option<Ident>,
        span: Span,
    },
    /// `x @ pattern` — bind the whole value, then narrow.
    At {
        name: Ident,
        inner: Box<Pattern>,
        span: Span,
    },
    /// `Approved(p1, ...)` — sum variant with payload subpatterns;
    /// also `Some(p)`, `Ok(p)`, `Err(p)`.
    /// `module` is the import alias of `lib.Shade(n)`.
    Variant {
        name: Ident,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        module: Option<Ident>,
        args: Vec<Pattern>,
        span: Span,
    },
    /// `Decision { refund: true, amount, .. }` — record destructure.
    /// A field without a subpattern is shorthand for binding the
    /// field's name; `rest` is the `..` marker.
    Record {
        name: Ident,
        fields: Vec<FieldPattern>,
        rest: bool,
        span: Span,
    },
}

impl Pattern {
    pub fn span(&self) -> Span {
        match self {
            Pattern::Wildcard { span }
            | Pattern::Literal { span, .. }
            | Pattern::Name { span, .. }
            | Pattern::At { span, .. }
            | Pattern::Variant { span, .. }
            | Pattern::Record { span, .. } => *span,
        }
    }
}

/// One field inside a record pattern (slice 45i).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldPattern {
    pub name: Ident,
    /// `None` is the shorthand form: `{ amount }` binds `amount`.
    pub pattern: Option<Pattern>,
    pub span: Span,
}

/// Binary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BinaryOp {
    // Arithmetic
    Add,
    Sub,
    Mul,
    Div,
    Mod,

    // Comparison
    Eq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,

    // Logical
    And,
    Or,
}

impl BinaryOp {
    /// The operator's name in a `Derived` provenance entry: what the
    /// result of an operator on a grounded value records it was made by.
    /// It is recorded provenance and feeds replay, so it must stay
    /// byte-stable. The interpreter and native code both ask here, so the
    /// two tiers record the same name. `and` and `or` short-circuit and
    /// never make a derived value.
    pub fn provenance_label(self) -> &'static str {
        match self {
            BinaryOp::Add => "add",
            BinaryOp::Sub => "sub",
            BinaryOp::Mul => "mul",
            BinaryOp::Div => "div",
            BinaryOp::Mod => "mod",
            BinaryOp::Eq => "eq",
            BinaryOp::NotEq => "ne",
            BinaryOp::Lt => "lt",
            BinaryOp::LtEq => "le",
            BinaryOp::Gt => "gt",
            BinaryOp::GtEq => "ge",
            BinaryOp::And => "and",
            BinaryOp::Or => "or",
        }
    }
}

/// Unary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnaryOp {
    Neg,
    /// Unary `+` (slice 45q): numeric identity. Type-checked like
    /// `Neg` (Int/Float only — `+"s"` is a type error), then
    /// lowered to the bare operand (no IR footprint).
    Pos,
    Not,
}
