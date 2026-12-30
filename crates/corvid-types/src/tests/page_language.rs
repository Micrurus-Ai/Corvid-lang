//! `page language: "fr"` (docs/proposals/a-servers-pages-say-their-language.md,
//! market readiness item 240): the tag is read as a `Locale` is, and a
//! server whose routes answer `html` and says no language is warned about
//! once, by name.

use super::check;

fn errors(program: &str) -> Vec<(String, String)> {
    check(program).errors.iter().map(|e| (e.kind.code().to_string(), e.kind.message())).collect()
}

fn warnings(program: &str) -> Vec<(String, String)> {
    check(program).warnings.iter().map(|w| (w.kind.code().to_string(), w.kind.message())).collect()
}

/// A server with two page routes, a JSON route, and `line` after its
/// time limit, when there is one.
fn library(line: &str) -> String {
    format!(
        "traces: none\n\nserver library:\n    timeout: 30s\n{line}    route GET \"/\" -> html:\n        return \"<h1>Library</h1>\"\n    route GET \"/books\" -> html:\n        return \"<h1>Books</h1>\"\n    route GET \"/count\" -> json Int:\n        return 3\n"
    )
}

#[test]
fn a_language_corvid_knows_is_accepted() {
    for tag in ["en", "fr", "pt-BR", "sw", "zh-Hant-TW"] {
        let program = library(&format!("    page language: \"{tag}\"\n"));
        assert!(errors(&program).is_empty(), "{tag}: {:?}", errors(&program));
        assert!(warnings(&program).is_empty(), "{tag}: {:?}", warnings(&program));
    }
}

#[test]
fn a_tag_that_is_not_a_language_is_a_compile_error_naming_it() {
    assert_eq!(
        errors(&library("    page language: \"en_US!\"\n")),
        [(
            "E0743".to_string(),
            "server `library`'s `page language: \"en_US!\"` is not a language tag Corvid knows: it is not a well-formed BCP 47 tag such as en-US".to_string()
        )]
    );
    assert_eq!(
        errors(&library("    page language: \"tlh\"\n")),
        [(
            "E0743".to_string(),
            "server `library`'s `page language: \"tlh\"` is not a language tag Corvid knows: CLDR has no data for its language".to_string()
        )]
    );
}

#[test]
fn a_server_of_pages_that_says_no_language_is_warned_once_by_name() {
    let program = library("");
    assert!(errors(&program).is_empty(), "{:?}", errors(&program));
    assert_eq!(
        warnings(&program),
        [(
            "W0702".to_string(),
            "the pages of server `library` do not say their language: add `page language: \"en\"` (or the language they are written in) to the server".to_string()
        )],
        "one warning for the server, not one per route"
    );
}

#[test]
fn each_server_of_pages_is_named_and_a_server_with_no_pages_is_not() {
    let program = "traces: none\n\nserver shop:\n    timeout: 30s\n    route GET \"/\" -> html:\n        return \"<h1>Shop</h1>\"\n\nserver api:\n    timeout: 30s\n    route GET \"/count\" -> json Int:\n        return 3\n\nserver desk:\n    timeout: 30s\n    page language: \"fr\"\n    route GET \"/\" -> html:\n        return \"<h1>Bureau</h1>\"\n";
    let named: Vec<String> = warnings(program).into_iter().map(|(code, message)| format!("{code} {message}")).collect();
    assert_eq!(named.len(), 1, "{named:?}");
    assert!(named[0].starts_with("W0702 the pages of server `shop` "), "{named:?}");
}

#[test]
fn a_server_with_no_page_routes_may_say_a_language_and_is_not_warned() {
    let program = "traces: none\n\nserver api:\n    timeout: 30s\n    page language: \"en\"\n    route GET \"/count\" -> json Int:\n        return 3\n";
    assert!(errors(program).is_empty(), "{:?}", errors(program));
    assert!(warnings(program).is_empty(), "{:?}", warnings(program));
}
