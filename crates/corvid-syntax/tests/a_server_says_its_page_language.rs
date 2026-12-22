//! `page language: "fr"` (docs/proposals/a-servers-pages-say-their-language.md,
//! market readiness item 240): a server says once what language its pages
//! are written in. `page` and `language` are read that way only at the
//! start of a line of a `server` block, so both keep every meaning they
//! had elsewhere.

use corvid_ast::Decl;
use corvid_syntax::{lex, parse_file};

fn parsed(source: &str) -> (Vec<Decl>, Vec<String>) {
    let tokens = lex(source).expect("the source lexes");
    let (file, errors) = parse_file(&tokens);
    (file.decls, errors.iter().map(|error| format!("{} {}", error.kind.code(), error.kind)).collect())
}

fn server(source: &str) -> corvid_ast::ServerDecl {
    let (decls, errors) = parsed(source);
    assert!(errors.is_empty(), "{errors:#?}");
    decls
        .into_iter()
        .find_map(|decl| match decl {
            Decl::Server(server) => Some(server),
            _ => None,
        })
        .expect("a server")
}

const LIBRARY: &str = "server library:\n    page language: \"pt-BR\"\n    route GET \"/\" -> html:\n        return \"<h1>Biblioteca</h1>\"\n";

#[test]
fn the_line_holds_the_tag_as_written() {
    let library = server(LIBRARY);
    let declared = library.page_language.expect("the server says its language");
    assert_eq!(declared.tag, "pt-BR");
    assert_eq!(&LIBRARY[declared.span.start..declared.span.end], "page language: \"pt-BR\"");
    assert_eq!(library.routes.len(), 1, "the route after it is still read");
}

#[test]
fn a_server_that_says_nothing_has_no_language() {
    let source = "server library:\n    route GET \"/\" -> html:\n        return \"<h1>Library</h1>\"\n";
    assert_eq!(server(source).page_language, None);
}

#[test]
fn the_line_may_come_after_the_routes() {
    let source = "server library:\n    route GET \"/\" -> html:\n        return \"<h1>Library</h1>\"\n    page language: \"en\"\n";
    assert_eq!(server(source).page_language.map(|declared| declared.tag).as_deref(), Some("en"));
}

#[test]
fn a_second_line_is_refused() {
    let source = "server library:\n    page language: \"en\"\n    page language: \"fr\"\n    route GET \"/\" -> html:\n        return \"<h1>Library</h1>\"\n";
    let (_, errors) = parsed(source);
    assert!(errors.iter().any(|error| error.contains("a second `page language:`") && error.contains("at most one `page language:` in a server")), "{errors:#?}");
}

#[test]
fn the_language_is_written_as_text() {
    let source = "server library:\n    page language: en\n    route GET \"/\" -> html:\n        return \"<h1>Library</h1>\"\n";
    let (_, errors) = parsed(source);
    assert!(errors.iter().any(|error| error.contains("as in `page language: \\\"en\\\"`") || error.contains("as in `page language: \"en\"`")), "{errors:#?}");
}

#[test]
fn page_and_language_stay_ordinary_names_elsewhere() {
    let source = "agent main(page: String, language: String) -> String:\n    return page + language\n";
    let (_, errors) = parsed(source);
    assert!(errors.is_empty(), "{errors:#?}");
}
