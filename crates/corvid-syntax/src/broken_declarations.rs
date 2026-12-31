//! The declarations of a source that hold a syntax error.
//!
//! A line that does not parse is left out of its declaration, and a
//! declaration that does not parse out of the program, so the checks that
//! run next report what is missing: an undefined name, a body that ends
//! without returning. Those go when the syntax error is fixed, and shown
//! beside it they send the reader to lines that are not wrong. The compiler
//! and the browser's checker both leave them out by this one rule.

/// A top-level declaration that holds a syntax error: where its text is,
/// and the name it declares, when it declares one.
pub struct BrokenDeclaration {
    start: usize,
    end: usize,
    name: Option<String>,
}

impl BrokenDeclaration {
    /// Whether an error at `at` (a byte offset into the same source) that
    /// says `message` follows from this declaration not parsing: it lies in
    /// the declaration's text, or names what it declares.
    pub fn touches(&self, at: usize, message: &str) -> bool {
        if (self.start..self.end).contains(&at) {
            return true;
        }
        let Some(name) = &self.name else { return false };
        let quoted = format!("`{name}");
        message.match_indices(&quoted).any(|(at, _)| {
            let after = message[at + quoted.len()..].chars().next();
            !after.is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
    }
}

/// The top-level declarations of `source` that hold one of `errors`
/// (byte offsets). A declaration runs from its first unindented line, with
/// any `@` lines above it, to the next unindented line.
pub fn broken_declarations(source: &str, errors: impl Iterator<Item = usize>) -> Vec<BrokenDeclaration> {
    // Each unindented line that is not blank or a comment, by its offset.
    let mut tops: Vec<(usize, &str)> = Vec::new();
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        let text = line.trim_end();
        if !text.is_empty() && !text.starts_with([' ', '\t']) && !text.starts_with('#') {
            tops.push((offset, text));
        }
        offset += line.len();
    }
    let mut broken: Vec<BrokenDeclaration> = Vec::new();
    for error in errors {
        let Some(at) = tops.iter().rposition(|(start, _)| *start <= error) else { continue };
        // An `@` line belongs to the declaration below it.
        let mut first = at;
        while first > 0 && tops[first - 1].1.starts_with('@') {
            first -= 1;
        }
        let mut last = at;
        while tops[last].1.starts_with('@') && last + 1 < tops.len() {
            last += 1;
        }
        let start = tops[first].0;
        if broken.iter().any(|declaration| declaration.start == start) {
            continue;
        }
        let end = tops.get(last + 1).map_or(source.len(), |(next, _)| *next);
        broken.push(BrokenDeclaration { start, end, name: declared_name(tops[last].1) });
    }
    broken
}

/// The name a top-level line declares: `agent lend(...)` declares `lend`,
/// `public type Loan:` declares `Loan`.
fn declared_name(line: &str) -> Option<String> {
    let mut words = line.split(|c: char| c.is_whitespace() || c == '(' || c == ':' || c == '<').filter(|word| !word.is_empty());
    let mut keyword = words.next()?;
    if keyword == "public" {
        keyword = words.next()?;
    }
    let _ = keyword;
    let name = words.next()?;
    name.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_').then(|| name.to_string())
}

/// [`broken_declarations`] of `source`, for a caller that does not hold
/// its syntax errors. A source that does not lex has none: nothing of it is
/// checked further.
pub fn broken_declarations_in(source: &str) -> Vec<BrokenDeclaration> {
    let Ok(tokens) = crate::lex(source) else { return Vec::new() };
    let (_, errors) = crate::parse_file(&tokens);
    broken_declarations(source, errors.iter().map(|error| error.span.start))
}
