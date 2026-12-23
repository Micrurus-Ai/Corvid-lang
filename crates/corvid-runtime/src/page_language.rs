//! The language a page says it is written in
//! (docs/proposals/a-servers-pages-say-their-language.md): a server that
//! declares `page language: "fr"` writes `lang="fr"` on each page whose
//! `<html>` says no language of its own. A page that already says one
//! (`ui.page_in_language`, or the program's own HTML) keeps what it says.
//! Both servers call this from the step that finishes a page
//! (`crate::page_look::with_the_look_it_declares`), after a part of a page
//! has been finished into a whole one (`crate::page_part`).

/// Write `lang="<language>"` on the page's `<html>` when it has no `lang`.
/// A page with no `<html>` element (a part a script fetched) is left as it is, as is a
/// language that is not a tag: the checker reads every declared language
/// as a `Locale` before a server starts, so one never reaches here.
pub fn with_language(document: &mut String, language: &str) {
    if language.is_empty() || !language.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-') {
        return;
    }
    let Some(name_end) = html_name_end(document) else {
        return;
    };
    if says_its_language(&document[name_end..]) {
        return;
    }
    document.insert_str(name_end, &format!(" lang=\"{language}\""));
}

/// Whether an `<html>` start tag, read from just after its name, names a
/// `lang`. It is read attribute by attribute as a browser reads it, up to
/// the `>` that is not inside a quoted value, so a value that holds the
/// word (`class="a lang b"`) is not one.
fn says_its_language(after_name: &str) -> bool {
    let ends_name = |c: char| c.is_ascii_whitespace() || c == '=' || c == '/' || c == '>';
    let mut rest = after_name;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        let Some(first) = rest.chars().next() else { return false };
        if first == '>' {
            return false;
        }
        let name_len = match rest.find(ends_name) {
            Some(0) => first.len_utf8(),
            Some(len) => len,
            None => rest.len(),
        };
        if rest[..name_len].eq_ignore_ascii_case("lang") {
            return true;
        }
        rest = rest[name_len..].trim_start_matches(|c: char| c.is_ascii_whitespace());
        if let Some(value) = rest.strip_prefix('=') {
            let value = value.trim_start_matches(|c: char| c.is_ascii_whitespace());
            rest = match value.chars().next() {
                Some(quote @ ('"' | '\'')) => value[1..].find(quote).map_or("", |end| &value[end + 2..]),
                _ => value.find(|c: char| c.is_ascii_whitespace() || c == '>').map_or("", |end| &value[end..]),
            };
        }
    }
}

/// Where the name of the page's `<html>` start tag ends, read in any
/// case; `<html-x>` or `<htmlfoo>` is not it.
fn html_name_end(document: &str) -> Option<usize> {
    start_tag_name_end(document, "html")
}

/// Where the name of the first `<name>` start tag ends, read in any case;
/// a longer name that begins with it (`<header>` for `head`) is not it.
/// `name` is lower case.
pub(crate) fn start_tag_name_end(document: &str, name: &str) -> Option<usize> {
    let lower = document.to_ascii_lowercase();
    let open = format!("<{name}");
    let mut from = 0;
    while let Some(found) = lower[from..].find(&open) {
        let name_end = from + found + open.len();
        match lower.as_bytes().get(name_end) {
            Some(b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'/') => return Some(name_end),
            _ => from = name_end,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given(document: &str, language: &str) -> String {
        let mut page = document.to_string();
        with_language(&mut page, language);
        page
    }

    #[test]
    fn a_page_that_says_no_language_is_given_the_declared_one() {
        assert_eq!(given("<!doctype html><html><head></head></html>", "fr"), "<!doctype html><html lang=\"fr\"><head></head></html>");
        assert_eq!(given("<!DOCTYPE html>\n<HTML class=\"x\">", "pt-BR"), "<!DOCTYPE html>\n<HTML lang=\"pt-BR\" class=\"x\">");
    }

    #[test]
    fn a_page_that_says_its_language_keeps_it() {
        for page in [
            "<html lang=\"de\"><head></head></html>",
            "<html LANG='de'>",
            "<html class=\"x\" lang=de>",
            "<html\nlang=\"de\">",
            "<html data-note=\"a > b\" lang=\"de\">",
        ] {
            assert_eq!(given(page, "fr"), page, "{page}");
        }
    }

    #[test]
    fn an_attribute_that_only_contains_lang_is_not_a_language() {
        assert_eq!(given("<html data-lang=\"x\" xml:language=\"y\">", "fr"), "<html lang=\"fr\" data-lang=\"x\" xml:language=\"y\">");
        assert_eq!(given("<html class=\"a lang b\">", "fr"), "<html lang=\"fr\" class=\"a lang b\">");
    }

    #[test]
    fn a_fragment_and_an_element_that_starts_with_html_are_left_alone() {
        for page in ["<h1>Seats</h1>", "<html-card></html-card>", "<htmlx>"] {
            assert_eq!(given(page, "fr"), page, "{page}");
        }
        assert_eq!(given("<html-card></html-card><html>", "fr"), "<html-card></html-card><html lang=\"fr\">");
    }

    #[test]
    fn a_language_that_is_not_a_tag_is_never_written() {
        assert_eq!(given("<html>", "fr\" onload=\"x"), "<html>");
        assert_eq!(given("<html>", ""), "<html>");
    }
}
