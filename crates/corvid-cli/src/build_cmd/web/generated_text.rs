//! Errors a web build finds in text it generated, shown at the author's own
//! source. The build appends a `server component_page` to a component-only
//! `src/main.cor`, and component handlers to `src/events.cor`; an error past
//! the author's text would point at lines the author's file does not have.
//! No such error is dropped: each is moved to the author's line it came from,
//! and says so.

use corvid_ast::Span;
use corvid_driver::Diagnostic;
use std::{path::Path, sync::Arc};

/// The errors from compiling `src/main.cor` with the generated page server
/// appended after the author's first `authored_len` bytes, each one past the
/// author's text moved to the author's `component` keyword. The one the
/// author can always meet, no `traces:` declaration, says what line to add.
pub(super) fn page_server_errors(
    errors: Vec<Diagnostic>,
    authored_len: usize,
    component: &str,
    component_span: Span,
) -> Vec<Diagnostic> {
    errors
        .into_iter()
        .map(|error| {
            if error.origin.is_some() || error.span.start < authored_len {
                return error;
            }
            let span = Span::new(component_span.start, component_span.end);
            if error.code == "E0723" {
                // The generated server has no other `traces:` problem: it
                // declares no `traces:` of its own.
                return Diagnostic {
                    message: format!(
                        "`src/main.cor` has no server, so the build serves component `{component}` as a page, and the file does not say whether the requests people send that page are recorded"
                    ),
                    hint: Some(
                        "add `traces: none` as the first line of `src/main.cor` to record nothing, or a `traces:` block with `location:` and `keep:` to record each request".into(),
                    ),
                    span,
                    ..error
                };
            }
            let hint = match &error.hint {
                Some(hint) => format!("this is in the page server the build writes for component `{component}`, since `src/main.cor` has no server of its own; {hint}"),
                None => format!("this is in the page server the build writes for component `{component}`, since `src/main.cor` has no server of its own"),
            };
            Diagnostic { hint: Some(hint), span, ..error }
        })
        .collect()
}

/// The errors from compiling a staged `src/events.cor` whose first
/// `authored_len` bytes are the author's, each one past them moved to the
/// author's event the generated handler line came from, read through
/// `corvid_driver::component_location`. A line it cannot place goes to the
/// first event, never dropped.
pub(super) fn handler_errors(
    errors: Vec<Diagnostic>,
    staged: &str,
    authored_len: usize,
    first_component_line: usize,
    component_locations: &[String],
    root: &Path,
) -> Vec<Diagnostic> {
    errors
        .into_iter()
        .map(|error| {
            if error.origin.is_some() || error.span.start < authored_len {
                return error;
            }
            let (line, _) = corvid_ast::line_column(staged, error.span.start);
            let location = corvid_driver::component_location(line, first_component_line, component_locations)
                .or_else(|| component_locations.first());
            let Some((path, text, offset)) = location.and_then(|location| read_location(root, location)) else {
                return error;
            };
            let note = "this is in the browser handler the build makes from this event";
            let hint = match &error.hint {
                Some(hint) => format!("{note}; {hint}"),
                None => note.to_owned(),
            };
            Diagnostic {
                origin: Some((path, Arc::new(text))),
                span: Span::new(offset, offset),
                hint: Some(hint),
                ..error
            }
        })
        .collect()
}

/// A `path:line:column` location, as the web build records each event,
/// read against the author's file under `root`: its path, text and byte
/// offset.
fn read_location(root: &Path, location: &str) -> Option<(std::path::PathBuf, String, usize)> {
    let mut parts = location.rsplitn(3, ':');
    let column: usize = parts.next()?.parse().ok()?;
    let line: usize = parts.next()?.parse().ok()?;
    let path = root.join(parts.next()?);
    let text = std::fs::read_to_string(&path).ok()?;
    let offset = offset_of(&text, line, column)?;
    Some((path, text, offset))
}

/// The byte offset of a 1-based line and character column.
fn offset_of(text: &str, line: usize, column: usize) -> Option<usize> {
    let line_start = if line == 1 {
        0
    } else {
        text.match_indices('\n').nth(line - 2)?.0 + 1
    };
    let rest = &text[line_start..];
    let within = rest.char_indices().nth(column.saturating_sub(1)).map_or(rest.len(), |(at, _)| at);
    Some(line_start + within)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(at: usize, code: &'static str) -> Diagnostic {
        Diagnostic { origin: None, span: Span::new(at, at + 1), message: "problem".into(), hint: None, code }
    }

    #[test]
    fn an_error_in_the_authors_text_is_left_where_it_is() {
        let kept = page_server_errors(vec![error(3, "E0723")], 10, "Counter", Span::new(0, 9));
        assert_eq!(kept[0].span.start, 3);
        assert_eq!(kept[0].message, "problem");
    }

    #[test]
    fn a_missing_traces_in_the_generated_server_names_the_line_to_add() {
        let moved = page_server_errors(vec![error(40, "E0723")], 10, "Counter", Span::new(2, 11));
        assert_eq!(moved.len(), 1);
        assert_eq!((moved[0].span.start, moved[0].span.end), (2, 11));
        assert!(moved[0].message.contains("component `Counter`"), "{}", moved[0].message);
        assert!(moved[0].hint.as_deref().unwrap().contains("`traces: none`"));
    }

    #[test]
    fn any_other_error_in_the_generated_server_is_moved_not_dropped() {
        let moved = page_server_errors(vec![error(40, "E0201")], 10, "Counter", Span::new(2, 11));
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].span.start, 2);
        assert_eq!(moved[0].message, "problem");
        assert!(moved[0].hint.as_deref().unwrap().contains("page server the build writes"));
    }

    #[test]
    fn an_error_in_a_generated_handler_moves_to_the_authors_event() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("src")).unwrap();
        let main = "traces: none\n\ncomponent Counter:\n    button(\"Add\") on click:\n";
        std::fs::write(root.path().join("src/main.cor"), main).unwrap();
        // Two author lines, a blank line, then the generated handler's
        // lines, the first of which is staged line 4.
        let staged = "calc a() -> Int:\n    return 1\n\nagent __click(value: Int) -> Int:\n    return value + 1\n";
        let authored_len = "calc a() -> Int:\n    return 1\n".len();
        let at = staged.find("return value").unwrap();
        let locations = vec!["src/main.cor:4:5".to_owned(), "src/main.cor:4:19".to_owned()];
        let moved = handler_errors(vec![error(at, "E0201")], staged, authored_len, 4, &locations, root.path());
        assert_eq!(moved.len(), 1);
        let (path, text) = moved[0].origin.clone().expect("moved to the author's file");
        assert!(path.ends_with("src/main.cor"));
        assert_eq!(&text[moved[0].span.start..moved[0].span.start + 2], "on");
        assert_eq!(corvid_ast::line_column(&text, moved[0].span.start), (4, 19));
    }
}
