//! Token types produced by the lexer.

use corvid_ast::Span;
use serde::{Deserialize, Serialize};

/// A lexed token: kind + source location.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Token {
    pub kind: TokKind,
    pub span: Span,
}

impl Token {
    pub fn new(kind: TokKind, span: Span) -> Self {
        Self { kind, span }
    }
}

/// Every kind of token Corvid knows about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TokKind {
    // --- keywords: declarations ---
    KwAgent,
    KwTool,
    KwPrompt,
    KwEval,
    KwTest,
    KwFixture,
    KwMock,
    KwServer,
    KwSchedule,
    KwZone,
    KwType,
    KwSession,
    /// `identity <name>:` — the authenticated-user surface (slice 51g).
    KwIdentity,
    /// `connector <name>:` — the protocol-typed integration surface
    /// (slice 52g).
    KwConnector,
    KwMemory,
    KwImport,
    KwAs,
    KwPub,
    KwExtern,
    /// `extend T:` — method-attachment block.
    KwExtend,
    /// `public` — visibility modifier on methods inside
    /// `extend` blocks. Default without the keyword is private
    /// (file-scoped).
    KwPublic,
    /// `package` — used inside `public(package)` to scope visibility
    /// to the declaring package once package-level visibility exists.
    KwPackage,
    KwTry,
    KwOn,
    KwError,
    KwRetry,
    KwTimes,
    KwBackoff,
    KwLinear,
    KwExponential,

    // --- keywords: effect system ---
    KwApprove,
    KwDangerous,
    KwEffect,
    KwUses,
    KwAssert,
    KwAssertSnapshot,

    // --- keywords: typed model substrate (Phase 20h) ---
    KwModel,
    /// `requires:` clause on a prompt — sets the minimum capability
    /// level the LLM dispatch must satisfy.
    KwRequires,
    /// `route:` clause on a prompt — pattern-dispatched model
    /// selection per-call.
    KwRoute,
    /// `progressive:` clause on a prompt — try cheap model first,
    /// escalate to a stronger model if output confidence falls
    /// below the declared threshold.
    KwProgressive,
    /// `below` — used inside a `progressive:` stage to declare the
    /// confidence threshold below which escalation fires.
    KwBelow,
    /// `rollout` — one-liner A/B variant dispatch on a prompt.
    /// `rollout 10% variant, else baseline` routes ~10% of calls
    /// to `variant` and the rest to `baseline`.
    KwRollout,
    /// `ensemble` — concurrent dispatch to multiple models with
    /// a deterministic vote strategy. `ensemble [m1, m2, m3] vote
    /// majority` fires all three in parallel and returns the
    /// majority's answer.
    KwEnsemble,
    /// `vote` — names the voting strategy inside an `ensemble`
    /// clause. Currently only `majority` is supported.
    KwVote,
    /// `adversarial:` — block opening a three-stage
    /// propose / challenge / adjudicate pipeline.
    KwAdversarial,
    /// `propose:` — stage 1 of an adversarial pipeline.
    KwPropose,
    /// `challenge:` — stage 2 of an adversarial pipeline.
    KwChallenge,
    /// `adjudicate:` — stage 3 of an adversarial pipeline.
    KwAdjudicate,

    // --- keywords: control flow ---
    KwIf,
    KwElse,
    KwElif,
    KwFor,
    /// `while` — conditional loop (slice 45k).
    KwWhile,
    KwIn,
    KwReturn,
    KwYield,
    KwBreak,
    KwContinue,
    KwPass,

    /// `match` — pattern-matching expression (slice 45i).
    KwMatch,

    /// `fn` — lambda expressions `fn (x) -> expr` (slice 45j) and
    /// pure function declarations (slice 45r).
    KwFn,

    // --- keywords: replay language primitive (Phase 21) ---
    /// `replay <trace>:` — opens a replay block that pattern-matches
    /// recorded trace events and dispatches to arm bodies.
    KwReplay,
    /// `when <event_pattern> -> <expr>` — one arm of a replay block.
    /// Paired with `else` for the fallback arm.
    KwWhen,

    // --- keywords: values ---
    KwTrue,
    KwFalse,
    KwNothing,

    // --- keywords: logical ---
    KwAnd,
    KwOr,
    KwNot,

    // --- punctuation ---
    LParen,   // (
    RParen,   // )
    LBracket, // [
    RBracket, // ]
    LBrace,   // {
    RBrace,   // }
    Colon,    // :
    Comma,    // ,
    Dot,      // .
    Arrow,    // ->
    Question, // ?
    At,       // @
    Apostrophe, // '
    Dollar,   // $

    // --- operators ---
    Assign,  // =
    Eq,      // ==
    NotEq,   // !=
    Lt,      // <
    LtEq,    // <=
    Gt,      // >
    GtEq,    // >=
    Plus,    // +
    Minus,   // -
    Star,    // *
    Slash,   // /
    Percent, // %

    /// `|` — sum-type variant introducer (slice 45h).
    Pipe,

    // --- compound assignment (slice 45b) ---
    PlusEq,    // +=
    MinusEq,   // -=
    StarEq,    // *=
    SlashEq,   // /=
    PercentEq, // %=

    // --- literals ---
    Ident(String),
    Int(i64),
    /// A float literal and its exact source digits (`2.50`). The text
    /// lets a literal used as a `Decimal` keep every digit and its scale.
    Float { value: f64, text: String },
    StringLit(String),

    // --- structural (produced by indent pass) ---
    Newline,
    Indent,
    Dedent,

    // --- end of input ---
    Eof,
}

/// The keyword table, written once: each keyword's text and its token.
/// It gives [`TokKind::keyword_from`], which the lexer reads a word by,
/// and [`TokKind::keyword_text`], which an error names a keyword by, so
/// the two can never disagree.
macro_rules! keywords {
    ($($text:literal => $kind:ident,)*) => {
        /// If `s` is a Corvid keyword, return the matching `TokKind`.
        pub fn keyword_from(s: &str) -> Option<TokKind> {
            Some(match s {
                $($text => TokKind::$kind,)*
                _ => return None,
            })
        }

        /// The keyword this token is, as written in source.
        pub fn keyword_text(&self) -> Option<&'static str> {
            Some(match self {
                $(TokKind::$kind => $text,)*
                _ => return None,
            })
        }

        /// Every keyword, as written in source, in the table's order.
        pub const KEYWORDS: &'static [&'static str] = &[$($text,)*];
    };
}

impl TokKind {
    keywords! {
        "agent" => KwAgent,
        "tool" => KwTool,
        "prompt" => KwPrompt,
        "eval" => KwEval,
        "test" => KwTest,
        "fixture" => KwFixture,
        "mock" => KwMock,
        "server" => KwServer,
        "schedule" => KwSchedule,
        "zone" => KwZone,
        "type" => KwType,
        "session" => KwSession,
        "identity" => KwIdentity,
        "connector" => KwConnector,
        "memory" => KwMemory,
        "import" => KwImport,
        "as" => KwAs,
        "pub" => KwPub,
        "extern" => KwExtern,
        "extend" => KwExtend,
        "public" => KwPublic,
        "package" => KwPackage,
        "try" => KwTry,
        "on" => KwOn,
        "error" => KwError,
        "retry" => KwRetry,
        "times" => KwTimes,
        "backoff" => KwBackoff,
        "linear" => KwLinear,
        "exponential" => KwExponential,
        "approve" => KwApprove,
        "dangerous" => KwDangerous,
        "effect" => KwEffect,
        "uses" => KwUses,
        "assert" => KwAssert,
        "assert_snapshot" => KwAssertSnapshot,
        "model" => KwModel,
        "requires" => KwRequires,
        "route" => KwRoute,
        "progressive" => KwProgressive,
        "below" => KwBelow,
        "rollout" => KwRollout,
        "ensemble" => KwEnsemble,
        "vote" => KwVote,
        "adversarial" => KwAdversarial,
        "propose" => KwPropose,
        "challenge" => KwChallenge,
        "adjudicate" => KwAdjudicate,
        "if" => KwIf,
        "else" => KwElse,
        "elif" => KwElif,
        "for" => KwFor,
        "while" => KwWhile,
        "in" => KwIn,
        "return" => KwReturn,
        "yield" => KwYield,
        "break" => KwBreak,
        "continue" => KwContinue,
        "pass" => KwPass,
        "replay" => KwReplay,
        "match" => KwMatch,
        "fn" => KwFn,
        "when" => KwWhen,
        "true" => KwTrue,
        "false" => KwFalse,
        "nothing" => KwNothing,
        "and" => KwAnd,
        "or" => KwOr,
        "not" => KwNot,
    }

    /// How this token is written in source, when it is always written
    /// the same way: a keyword or a piece of punctuation. A name, a
    /// literal and the structural tokens have no one spelling.
    pub fn spelling(&self) -> Option<&'static str> {
        if let Some(keyword) = self.keyword_text() {
            return Some(keyword);
        }
        Some(match self {
            TokKind::LParen => "(",
            TokKind::RParen => ")",
            TokKind::LBracket => "[",
            TokKind::RBracket => "]",
            TokKind::LBrace => "{",
            TokKind::RBrace => "}",
            TokKind::Colon => ":",
            TokKind::Comma => ",",
            TokKind::Dot => ".",
            TokKind::Arrow => "->",
            TokKind::Question => "?",
            TokKind::At => "@",
            TokKind::Apostrophe => "'",
            TokKind::Dollar => "$",
            TokKind::Assign => "=",
            TokKind::Eq => "==",
            TokKind::NotEq => "!=",
            TokKind::Lt => "<",
            TokKind::LtEq => "<=",
            TokKind::Gt => ">",
            TokKind::GtEq => ">=",
            TokKind::Plus => "+",
            TokKind::Minus => "-",
            TokKind::Star => "*",
            TokKind::Slash => "/",
            TokKind::Percent => "%",
            TokKind::Pipe => "|",
            TokKind::PlusEq => "+=",
            TokKind::MinusEq => "-=",
            TokKind::StarEq => "*=",
            TokKind::SlashEq => "/=",
            TokKind::PercentEq => "%=",
            _ => return None,
        })
    }

    /// Is this a structural token emitted by the indent pass?
    pub fn is_structural(&self) -> bool {
        matches!(
            self,
            TokKind::Newline | TokKind::Indent | TokKind::Dedent | TokKind::Eof
        )
    }
}
