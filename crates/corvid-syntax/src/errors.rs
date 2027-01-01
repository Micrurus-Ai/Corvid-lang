//! Lexer error types.

use corvid_ast::Span;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct LexError {
    pub kind: LexErrorKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub kind: ParseErrorKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParseErrorKind {
    /// Parser reached EOF but expected more tokens.
    UnexpectedEof,
    /// Found one token; expected something else. `got` is a human-readable
    /// description of what we saw.
    UnexpectedToken {
        got: String,
        expected: String,
    },
    /// `a < b < c` — chained comparison, disallowed in v0.1.
    ChainedComparison,
    /// Something inside parentheses didn't close.
    UnclosedParen,
    /// Something inside brackets didn't close.
    UnclosedBracket,
    /// A block had no statements. Use `pass` for an intentional no-op.
    EmptyBlock,
    /// Expected the start of a block (indent) but found something else.
    ExpectedBlock,
    /// `pattern -> return x`: a match arm gives a value, and `return`
    /// belongs before the `match`. `pattern -> pass` has this code too: an
    /// arm that does nothing gives `nothing`.
    ReturnInMatchArm,
    /// `pattern -> pass`: `pass` is a statement, and an arm that does
    /// nothing gives `nothing`.
    PassInMatchArm,
    /// A match arm whose body is an indented block of statements.
    BlockInMatchArm,
    /// A line that is not an assertion after the first assertion of a
    /// `test` or `eval`. `declaration` is that keyword.
    SetupAfterAssertion { declaration: String },
    /// A line indented further than the line above it, where no block
    /// starts.
    UnexpectedIndent,
    /// A test's `caller:` line written in a way it cannot be read: a field
    /// written twice, one a caller does not have, a field a signed-in
    /// person needs missing, a value that is not a string or a list of strings,
    /// a second `caller:` line, the line below setup or an assertion, or
    /// the line in an `eval`. `problem` says which, and what to write.
    TestCallerLine { problem: String },
    /// A word the language keeps for itself, written where a name goes:
    /// a field, a parameter or a local named `tool`. It is
    /// `UnexpectedToken` for this one case and carries its code, said in
    /// words that name the word and offer another. `word` is the
    /// reserved word as written.
    ReservedWordAsName { word: &'static str },
    /// `return status 422` with no page after the number: a route refuses
    /// a request with a page that says why.
    RefusalWithoutPage { code: i64 },
    /// A line written as another language writes it, such as `let x = 1` or
    /// `class Point:`. `wrote` is what was found, and `write` says how
    /// Corvid writes it.
    AnotherLanguage { wrote: String, write: String },
}

/// The name offered in place of a reserved word: the word with `_name`
/// after it (`tool_name`), which says what most such fields hold. No
/// keyword is spelled that way today; if one ever is, `the_` goes in
/// front instead. A test holds that the name offered is never reserved.
pub fn name_in_place_of(word: &str) -> String {
    let offered = format!("{word}_name");
    if crate::token::TokKind::keyword_from(&offered).is_none() {
        return offered;
    }
    format!("the_{word}")
}

impl ParseErrorKind {
    pub fn hint(&self) -> Option<String> {
        match self {
            Self::UnexpectedEof => Some("check the last unfinished line and line up each statement with the others in its block".into()),
            Self::UnexpectedIndent => Some("line this up with the previous statement, or end the line above with `:` to start a block".into()),
            Self::ExpectedBlock => Some("indent the next line under the line ending in `:`".into()),
            Self::EmptyBlock => Some("write `pass` on an indented line if this block should do nothing".into()),
            Self::UnexpectedToken { expected, .. } if expected.starts_with("a name") => Some("write a name such as `reviewer` here".into()),
            Self::ReservedWordAsName { word } => {
                let offered = name_in_place_of(word);
                Some(format!("use another name, such as `{offered}`: write `{offered}` here and wherever this name is used"))
            }
            Self::PassInMatchArm => Some("for an arm that does nothing, write `nothing` in its place: `Err(_) -> nothing`".into()),
            Self::RefusalWithoutPage { code } => Some(format!("write the page after the number: `return status {code} \"<h1>Choose at most four seats</h1>\"`")),
            _ => None,
        }
    }

    /// This parser error's code: `E005x`.
    /// Declared, never inferred from the message; codes are unique across
    /// every diagnostic kind ([diagnostic codes](../../../docs/proposals/diagnostic-codes.md)).
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnexpectedEof { .. } => "E0055",
            Self::UnexpectedToken { .. } | Self::ReservedWordAsName { .. } => "E0056",
            Self::ChainedComparison { .. } => "E0051",
            Self::UnclosedParen { .. } => "E0052",
            Self::UnclosedBracket { .. } => "E0057",
            Self::EmptyBlock { .. } => "E0054",
            Self::ExpectedBlock { .. } => "E0053",
            Self::ReturnInMatchArm | Self::PassInMatchArm => "E0058",
            Self::BlockInMatchArm => "E0059",
            Self::SetupAfterAssertion { .. } => "E0060",
            Self::UnexpectedIndent => "E0061",
            // E0062 is retired: `mock ai.lookup(...)` was refused with it
            // until it was built. Its number is not reused.
            Self::TestCallerLine { .. } => "E0063",
            Self::RefusalWithoutPage { .. } => "E0064",
            Self::AnotherLanguage { .. } => "E0065",
        }
    }
}

impl fmt::Display for ParseErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of input"),
            Self::UnexpectedIndent => write!(
                f,
                "this line is indented further than the line above it, and no block starts there; a block starts only after a line that ends with `:`"
            ),
            Self::UnexpectedToken { got, expected } => {
                write!(f, "found {got}, expected {expected}")
            }
            Self::ChainedComparison => write!(
                f,
                "chained comparisons are not allowed (use `and` to combine)"
            ),
            Self::ReservedWordAsName { word } => write!(
                f,
                "`{word}` is a word the language keeps for itself, so it cannot be a name here"
            ),
            Self::UnclosedParen => write!(f, "unclosed `(`"),
            Self::UnclosedBracket => write!(f, "unclosed `[`"),
            Self::EmptyBlock => {
                write!(f, "block is empty (use `pass` for an intentional no-op)")
            }
            Self::ExpectedBlock => write!(f, "expected an indented block here"),
            Self::ReturnInMatchArm => write!(
                f,
                "a match arm gives a value, so it cannot start with `return`; to return what the match gives, write `return match ...:` and give each arm its value"
            ),
            Self::PassInMatchArm => write!(f, "a match arm gives a value, so it cannot be `pass`"),
            Self::BlockInMatchArm => write!(
                f,
                "a match arm is one expression after `->`, and this one is a block of statements, which is not supported yet; put the statements in a `calc` or an `agent` and call it from the arm"
            ),
            Self::SetupAfterAssertion { declaration } => write!(
                f,
                "every line after the first `assert` of this {declaration} must be an assertion, and setup between assertions is not supported yet; move this line above the first `assert`, or start another {declaration}"
            ),
            Self::TestCallerLine { problem } => f.write_str(problem),
            Self::AnotherLanguage { wrote, write } => write!(f, "Corvid does not write {wrote}: {write}"),
            Self::RefusalWithoutPage { code } => write!(
                f,
                "`return status {code}` refuses the request, and it needs the page that says why after the number"
            ),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}..{}] {}", self.span.start, self.span.end, self.kind)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LexErrorKind {
    /// A character we don't recognize (e.g. `!` alone, `$`, non-ASCII symbol).
    UnexpectedChar(char),

    /// A string literal was opened but never closed.
    UnterminatedString,

    /// A `\x` escape where `x` is not a known escape character.
    InvalidEscape(char),

    /// A `\u` with no character's number in braces after it, as written.
    InvalidCharacterNumber(String),

    /// A tab character was used for indentation.
    TabIndentation,

    /// A line indented less than its block, by an amount no block around
    /// it has. `found` is the line's indentation in spaces, `inner` that
    /// of the nearest block indented further, `outer` that of the nearest
    /// one indented less.
    InconsistentDedent { found: usize, inner: usize, outer: usize },

    /// A number literal couldn't be parsed.
    InvalidNumber(String),
}

impl LexErrorKind {
    pub fn hint(&self) -> Option<String> {
        match self {
            Self::UnexpectedChar(found) => crate::another_language::mark(*found).map(str::to_string),
            Self::InvalidEscape(_) => Some(
                r#"a text has these: `\n` (a new line), `\t` (a tab), `\r`, `\"`, `\\` (a backslash), `\0`, and `\u{a0}` (any character by its Unicode number)"#.into(),
            ),
            Self::InvalidCharacterNumber(_) => Some(
                r"write the character's Unicode number in braces, one to six digits of `0` to `9` and `a` to `f`: `\u{a0}` is a no-break space".into(),
            ),
            Self::TabIndentation => Some("replace the tab with spaces to line up with the other lines in this block".into()),
            Self::InconsistentDedent { inner, outer, .. } => Some(format!(
                "use {inner} spaces to stay in this block or {outer} to return to the block around it"
            )),
            _ => None,
        }
    }

    /// This lexer error's code: `E00xx`.
    /// Declared, never inferred from the message; codes are unique across
    /// every diagnostic kind ([diagnostic codes](../../../docs/proposals/diagnostic-codes.md)).
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnexpectedChar { .. } => "E0003",
            Self::UnterminatedString { .. } => "E0001",
            Self::InvalidEscape { .. } | Self::InvalidCharacterNumber { .. } => "E0004",
            Self::TabIndentation { .. } => "E0002",
            Self::InconsistentDedent { .. } => "E0005",
            Self::InvalidNumber { .. } => "E0006",
        }
    }
}

impl fmt::Display for LexErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedChar(c) => write!(f, "unexpected character `{c}`"),
            Self::UnterminatedString => write!(f, "unterminated string literal"),
            Self::InvalidEscape(c) => write!(f, "invalid escape sequence `\\{c}`"),
            Self::InvalidCharacterNumber(written) => write!(f, "`{written}` is no character"),
            Self::TabIndentation => {
                write!(f, "tab character used for indentation (use spaces)")
            }
            Self::InconsistentDedent { found, inner, outer } => {
                let spaces = |count: &usize| if *count == 1 { "1 space".to_string() } else { format!("{count} spaces") };
                write!(
                    f,
                    "this line is indented by {}, which matches no block around it; line it up with the block indented by {}, or with the one indented by {}",
                    spaces(found),
                    spaces(inner),
                    spaces(outer)
                )
            }
            Self::InvalidNumber(s) => write!(f, "invalid number literal `{s}`"),
        }
    }
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}..{}] {}", self.span.start, self.span.end, self.kind)
    }
}
