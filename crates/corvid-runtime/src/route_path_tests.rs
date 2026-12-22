//! Which route a path reaches (`route_path`).

use crate::route_path::{decoded, has_empty_segment, outranks, reaches};

#[test]
fn an_empty_segment_is_a_trailing_or_doubled_slash() {
    for path in ["/order/", "/order//", "//order", "/a//b", "//"] {
        assert!(has_empty_segment(path), "{path}");
    }
    for path in ["/", "/order", "/a/b", "/a%2F"] {
        assert!(!has_empty_segment(path), "{path}");
    }
}

fn named(pairs: &[(&str, &str)]) -> Option<Vec<(String, String)>> {
    Some(pairs.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect())
}

#[test]
fn a_path_reaches_a_route_only_as_declared() {
    assert_eq!(reaches("/order", "/order"), named(&[]));
    for other in ["/order/", "/order//", "//order", "/orders", "/Order", "/order/1", "/", ""] {
        assert_eq!(reaches("/order", other), None, "{other}");
    }
    assert_eq!(reaches("/", "/"), named(&[]));
    assert_eq!(reaches("/", "//"), None);
    // A declared segment is matched as written, never decoded.
    assert_eq!(reaches("/order", "/ord%65r"), None);
}

#[test]
fn a_named_segment_takes_one_segment_that_is_not_empty() {
    assert_eq!(reaches("/items/{id}", "/items/7"), named(&[("id", "7")]));
    for other in ["/items/", "/items//", "/items/7/", "/items//7", "/items/7/8", "/items"] {
        assert_eq!(reaches("/items/{id}", other), None, "{other}");
    }
    assert_eq!(
        reaches("/teams/{team}/people/{person}", "/teams/red/people/ana"),
        named(&[("team", "red"), ("person", "ana")])
    );
}

#[test]
fn a_named_segment_is_decoded_once() {
    assert_eq!(reaches("/echo/{word}", "/echo/caf%C3%A9"), named(&[("word", "café")]));
    assert_eq!(reaches("/echo/{word}", "/echo/a%2Fb"), named(&[("word", "a/b")]));
    assert_eq!(reaches("/echo/{word}", "/echo/50%2525"), named(&[("word", "50%25")]));
    assert_eq!(reaches("/echo/{word}", "/echo/a+b"), named(&[("word", "a+b")]));
    // Not UTF-8 once decoded: no route.
    assert_eq!(reaches("/echo/{word}", "/echo/%FF"), None);
    // A `%` without two hexadecimal digits is kept.
    assert_eq!(decoded("50%"), Some("50%".into()));
    assert_eq!(decoded("%zz"), Some("%zz".into()));
    assert_eq!(decoded("%4"), Some("%4".into()));
    assert_eq!(decoded("%41"), Some("A".into()));
    assert_eq!(decoded("a%4"), Some("a%4".into()));
}

#[test]
fn a_written_segment_outranks_a_named_one() {
    assert!(outranks("/items/new", "/items/{id}"));
    assert!(!outranks("/items/{id}", "/items/new"));
    assert!(outranks("/a/{x}/c", "/{y}/b/c"));
    assert!(!outranks("/items/{id}", "/items/{name}"));
    assert!(!outranks("/items/new", "/items/new"));
}

/// The text a built server carries is this module's text, and it names
/// nothing outside the standard library.
#[test]
fn the_text_a_built_server_carries_stands_alone() {
    assert!(crate::ROUTE_PATH_SOURCE.contains("pub fn reaches("));
    assert!(!crate::ROUTE_PATH_SOURCE.contains("crate::"), "the module names nothing else in the crate");
    assert!(!crate::ROUTE_PATH_SOURCE.contains("use "), "the module uses only names it defines and the standard library's prelude");
}
