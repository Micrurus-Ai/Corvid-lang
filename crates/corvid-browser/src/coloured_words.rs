//! The words to colour, handed to the page.
//!
//! The playground's editor colours a program as text. Which words belong
//! to the language is not the page's to decide: it asks here, and this
//! answers from `corvid_syntax::coloured_words`, the list the lexer and
//! the VS Code extension's grammar are held to. A word added to the
//! language is coloured in the playground with no change to the page.

use serde::Serialize;

/// The language's words, as the page colours them.
#[derive(Clone, Debug, Serialize)]
pub struct ColouredWords {
    /// The lexer's keywords. Never names.
    pub reserved: &'static [&'static str],
    /// Words the parser reads where the grammar expects them, which open a
    /// declaration or a clause.
    pub clause: &'static [&'static str],
}

/// The words the playground colours as part of the language.
pub fn coloured_words() -> ColouredWords {
    ColouredWords { reserved: corvid_syntax::coloured_words::reserved_words(), clause: corvid_syntax::coloured_words::CLAUSE_WORDS }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_is_given_the_syntax_crates_own_lists() {
        let words = coloured_words();
        assert!(words.reserved.contains(&"agent") && words.reserved.contains(&"return"));
        assert!(words.clause.contains(&"table") && words.clause.contains(&"choice"));
        assert_eq!(words.reserved.len() + words.clause.len(), corvid_syntax::coloured_words::coloured_words().len());
    }
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = colouredWords)]
pub fn coloured_words_wasm() -> JsValue {
    serde_wasm_bindgen::to_value(&coloured_words()).unwrap_or(JsValue::NULL)
}
