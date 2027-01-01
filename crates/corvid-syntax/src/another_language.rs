//! What a line reads like in the language its writer came from, and how
//! Corvid writes it. Each place the parser meets one asks here, so there
//! is one list. Every form given in backticks with a value in it is run
//! through the compiler by
//! `crates/corvid-driver/tests/words_of_other_languages.rs`: a message
//! that suggests a line that does not compile sends its reader in a circle.

use crate::errors::{ParseError, ParseErrorKind};
use crate::token::TokKind;
use corvid_ast::Span;

/// The error for `wrote`, which Corvid writes as `write` says.
pub(crate) fn told(wrote: &str, write: &str, span: Span) -> ParseError {
    ParseError { kind: ParseErrorKind::AnotherLanguage { wrote: wrote.into(), write: write.into() }, span }
}

/// A word that begins a statement elsewhere, with `next` after it on the
/// line. `let` alone may be a name of the program's own.
pub(crate) fn statement(word: &str, next: &TokKind) -> Option<&'static str> {
    match (word, next) {
        ("let" | "const" | "var" | "val" | "final" | "auto", TokKind::Ident(_)) => Some("a name takes its value with no word before it: `x = 1`"),
        ("raise" | "throw", TokKind::Ident(_) | TokKind::StringLit(_)) => {
            Some("a failure is a value: declare the result as `Result<Int, String>`, and write `return Err(\"too many\")`")
        }
        // Only with a value straight after it: `switch + 1` reads a name.
        ("switch" | "case", TokKind::Ident(_) | TokKind::Int(_) | TokKind::StringLit(_)) => {
            Some("a choice between values is a `match`, and each arm is `pattern -> value`")
        }
        _ => None,
    }
}

/// Whether an arm of a `match` begins as another language's does: `case 1`
/// or `default:`. Either word is a name an arm may bind, alone or with a
/// guard (`case if case > 1 -> ...`), so what follows it decides.
pub(crate) fn arm(word: &str, next: &TokKind) -> bool {
    match word {
        "case" => matches!(next, TokKind::Ident(_) | TokKind::Int(_) | TokKind::Float { .. } | TokKind::StringLit(_) | TokKind::KwTrue | TokKind::KwFalse),
        "default" => matches!(next, TokKind::Colon),
        _ => false,
    }
}

/// A word that begins a declaration elsewhere.
pub(crate) fn declaration(found: &TokKind, next: &TokKind) -> Option<(String, &'static str)> {
    let write = match found {
        TokKind::Slash if matches!(next, TokKind::Slash | TokKind::Star) => return Some(("`//`".into(), "a comment starts with `#`")),
        TokKind::Ident(word) => match word.as_str() {
            "class" | "struct" | "interface" | "record" | "dataclass" => "a record is `type Point:`, with a line such as `x: Int` for each field below it",
            "enum" | "union" => "a value that is one of a few is `choice Color:`, with each name on a line of its own below it",
            "async" => "nothing is marked `async`: an `agent` may wait for what it calls",
            "from" => "names come from another file with `import \"./kinds\" use Point`",
            "export" => "what another file may use is marked `public`, as in `public type Point:`",
            "let" | "const" | "var" | "val" | "final" if matches!(next, TokKind::Ident(_)) => {
                "a file holds declarations, and a fixed value is a `calc`: `calc limit() -> Int:`, with `return 10` below it"
            }
            _ => return None,
        },
        _ => return None,
    };
    Some((crate::parser::describe_token(found).replace("the name ", ""), write))
}

/// A mark another language uses that is none of Corvid's.
pub(crate) fn mark(found: char) -> Option<&'static str> {
    match found {
        ';' => Some("a line ends where it ends, so take the `;` out"),
        '&' => Some("write `and` between two conditions"),
        '!' => Some("write `not` before a condition"),
        _ => None,
    }
}
