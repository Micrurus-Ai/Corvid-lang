//! A declaration's text as it was written: its `@` annotations, its
//! visibility and the comments above it included.
//!
//! A declaration's span starts at its keyword, so the span alone would
//! drop an `@approval(...)` or `@budget(...)` above it. Each declaration's
//! text runs instead from the end of the one before it to its own end.
//! The REPL's source import and the change-impact question both read
//! declarations this way.

use corvid_ast::File;

/// The text of each of `file`'s declarations, in order, from `source`.
pub fn declaration_texts<'a>(source: &'a str, file: &File) -> Vec<&'a str> {
    let mut start = 0;
    file.decls
        .iter()
        .map(|decl| {
            let end = decl.span().end.min(source.len());
            // A block's span runs on through the blank lines after it; they
            // belong to no declaration, so a blank line added is no change.
            let text = source[start.min(end)..end].trim();
            start = end;
            text
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_annotation_stays_with_the_declaration_below_it() {
        let source = "fn one() -> Int:\n    return 1\n\n@budget($1.00)\nagent two() -> Int:\n    return one()\n";
        let (file, errors) = corvid_syntax::parse_file(&corvid_syntax::lex(source).unwrap());
        assert!(errors.is_empty(), "{errors:?}");
        let texts = declaration_texts(source, &file);
        assert_eq!(texts, ["fn one() -> Int:\n    return 1", "@budget($1.00)\nagent two() -> Int:\n    return one()"]);
    }
}
