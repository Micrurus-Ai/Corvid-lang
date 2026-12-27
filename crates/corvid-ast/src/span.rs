//! Source locations and identifiers.

use serde::{Deserialize, Serialize};

/// A byte range in a source file.
///
/// Every AST node carries one so diagnostics can point at the exact
/// characters the user wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    /// Token range inside a compiler expansion sharing this source location.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expansion: Option<(usize, usize)>,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self {
            start,
            end,
            expansion: None,
        }
    }

    pub fn expanded(self, token: usize) -> Self {
        Self {
            expansion: Some((token, token)),
            ..self
        }
    }

    /// Merge two spans into one that covers both.
    pub fn merge(self, other: Span) -> Span {
        Span {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
            expansion: match (self.expansion, other.expansion) {
                (Some((a, b)), Some((c, d))) => Some((a.min(c), b.max(d))),
                (left, right) => left.or(right),
            },
        }
    }
}

/// The 1-based line and column (in characters) of byte `offset` in
/// `source`: where a person finds it in an editor. An offset past the end
/// is the end; one inside a character is that character.
pub fn line_column(source: &str, offset: usize) -> (usize, usize) {
    let mut offset = offset.min(source.len());
    while !source.is_char_boundary(offset) {
        offset -= 1;
    }
    let before = &source[..offset];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (line, column)
}

/// Where `span` is in `source`, as a person reads it: the file `shown` as,
/// the line and column, the line itself, and a caret under the span on that
/// line. `None` when the span names nothing in the source (one the runtime
/// made up, or past its end). The interpreter shows a run error's place
/// with these lines, and a built program shows a failed call's place with
/// the same lines, written when it was built.
///
/// ```text
///   --> src/main.cor:16:12
///    |
/// 16 |     page = fetch(url)
///    |            ^^^^^^^^^^
/// ```
pub fn place_lines(shown: &str, source: &str, span: Span) -> Option<String> {
    if span.end == 0 || span.start >= source.len() {
        return None;
    }
    let (line, column) = line_column(source, span.start);
    let text = source.lines().nth(line - 1).unwrap_or("");
    let line_start = source[..span.start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = line_start + text.len();
    let marked = source[span.start..span.end.min(line_end).max(span.start)].chars().count().max(1);
    let gutter = " ".repeat(line.to_string().len());
    Some(format!(
        "{gutter}--> {shown}:{line}:{column}\n{gutter} |\n{line} | {text}\n{gutter} | {}{}\n",
        " ".repeat(column - 1),
        "^".repeat(marked),
    ))
}

/// An identifier — a name the user wrote in source, plus its location.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

impl Ident {
    pub fn new(name: impl Into<String>, span: Span) -> Self {
        Self {
            name: name.into(),
            span,
        }
    }
}

#[cfg(test)]
mod line_column_tests {
    use super::line_column;

    /// Lines and columns as an editor shows them: 1-based, columns in
    /// characters, an offset past the end at the end, and one inside a
    /// character at that character, never a panic (two of the copies this
    /// replaced sliced inside the character).
    #[test]
    fn lines_and_columns_are_what_an_editor_shows() {
        let source = "abc\ndéf\n日本";
        assert_eq!(line_column(source, 0), (1, 1));
        assert_eq!(line_column(source, 2), (1, 3));
        assert_eq!(line_column(source, 4), (2, 1));
        assert_eq!(line_column(source, 7), (2, 3), "é is one column");
        assert_eq!(line_column(source, 6), (2, 2), "inside é is at é");
        assert_eq!(line_column(source, 13), (3, 2), "inside 本 is at 本");
        assert_eq!(line_column(source, 1_000), (3, 3), "past the end is the end");
    }
}
