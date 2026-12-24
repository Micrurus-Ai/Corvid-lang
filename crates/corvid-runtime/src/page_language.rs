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
    // The page's `<html>` as a browser reads its tags (`crate::page_tags`):
    // one written inside a script's text or a comment is not it, and
    // `<html-x>` is not it.
    let Some(html) = crate::page_tags::tags(document).find(|tag| !tag.is_end && tag.name == "html") else {
        return;
    };
    if html.attribute(document, "lang").is_some() {
        return;
    }
    document.insert_str(html.name_end, &format!(" lang=\"{language}\""));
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
