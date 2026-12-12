//! The words an editor colours as part of the language.
//!
//! An editor colours text without parsing it, so it needs a list of words.
//! Every place that colours Corvid reads this one: the playground, through
//! the browser checker, and the VS Code extension's grammar, which a test
//! holds to it. A word added to the language is added here once.
//!
//! There are two kinds of word:
//!
//! - **Reserved words** are the lexer's keywords ([`TokKind::KEYWORDS`]).
//!   They are never names, so colouring them is always right, and the list
//!   cannot drift from the lexer because it is the lexer's own table.
//! - **Clause words** are read by the parser only where the grammar
//!   expects them (`table`, `choice`, `where`, `numbered`). Elsewhere each
//!   is an ordinary name. Colouring without parsing cannot tell the two
//!   apart, so this list holds only the words that open a declaration or a
//!   clause and are rare as names. The parser reads many more words in
//!   context (`text`, `state`, `min`, `status`); colouring those would
//!   paint ordinary variables, so they are left plain on purpose. So are
//!   `body`, `form` and `query`: a route's line reads them as clause
//!   words, and the same route then uses them as the names of its input
//!   (`return add_card(body)`), far more often.

use crate::TokKind;

/// Words the parser reads in context that open a declaration or a clause.
/// A test holds that each is not reserved and is read by the parser.
pub const CLAUSE_WORDS: &[&str] = &[
    "action",
    "atomic",
    "calc",
    "choice",
    "database",
    "from",
    "html",
    "json",
    "key",
    "numbered",
    "renamed",
    "retired",
    "table",
    "traces",
    "unique",
    "use",
    "where",
];

/// The reserved words: the lexer's keywords, as written in source.
pub fn reserved_words() -> &'static [&'static str] {
    TokKind::KEYWORDS
}

/// Every word to colour as part of the language, reserved words first.
pub fn coloured_words() -> Vec<&'static str> {
    reserved_words().iter().chain(CLAUSE_WORDS).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_words_are_exactly_what_the_lexer_reads_as_keywords() {
        assert!(!reserved_words().is_empty());
        for word in reserved_words() {
            let kind = TokKind::keyword_from(word).unwrap_or_else(|| panic!("`{word}` is listed and the lexer does not read it as a keyword"));
            assert_eq!(kind.keyword_text(), Some(*word));
        }
    }

    /// A clause word is one the parser really reads, and one the lexer
    /// leaves as a name. The parser's own source is the witness: every
    /// clause word appears there as a quoted word.
    #[test]
    fn clause_words_are_read_by_the_parser_and_are_not_reserved() {
        let parser = parser_source();
        for word in CLAUSE_WORDS {
            assert!(TokKind::keyword_from(word).is_none(), "`{word}` is reserved; it belongs to the lexer's table only");
            assert!(parser.contains(&format!("\"{word}\"")), "`{word}` is listed as a clause word and the parser never reads it");
        }
        let mut sorted = CLAUSE_WORDS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted, CLAUSE_WORDS, "clause words are kept in order, each once");
    }

    #[test]
    fn no_word_is_coloured_twice() {
        let mut all = coloured_words();
        let before = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), before);
    }

    /// Every `.rs` file of the parser, as one text.
    fn parser_source() -> String {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut text = std::fs::read_to_string(src.join("parser.rs")).expect("the parser");
        let mut pending = vec![src.join("parser")];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(&dir).expect("the parser's files").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    pending.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    text.push_str(&std::fs::read_to_string(&path).expect("a parser file"));
                }
            }
        }
        text
    }
}
