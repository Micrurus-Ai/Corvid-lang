//! A refusal page stays where it is (docs/proposals/html-refusal-status.md).
//! `return status 409 ui.redirect_page("en", "Booked", "/book")` compiled,
//! and both servers refused to send it, answering `500` with the reason.
//! The compiler sees the common shape, `ui.redirect_page` called straight
//! after the number, and refuses it at check, whatever the import of
//! `std:ui` is called. A page built some other way, such as one held in a
//! name first, is still refused by the servers when it is sent.

use corvid_driver::compile;

fn errors(source: &str) -> Vec<(&'static str, String, Option<String>)> {
    compile(source).diagnostics.into_iter().map(|d| (d.code, d.message, d.hint)).collect()
}

/// A page route whose import of `std:ui` is called `alias`, answering
/// `answer` when more than four seats are asked for.
fn booking(alias: &str, answer: &str) -> String {
    format!(
        "import \"std:ui\" as {alias}\n\ntype Booking:\n    seats: Int\n\ntraces: none\n\nserver tickets:\n    route POST \"/book\" form Booking -> html:\n        if body.seats > 4:\n{answer}\n        return \"<h1>Seats available</h1>\"\n"
    )
}

#[test]
fn a_refusal_that_moves_the_browser_on_is_a_compile_error() {
    for alias in ["ui", "screens"] {
        let program = booking(alias, &format!("            return status 409 {alias}.redirect_page(\"en\", \"Booked\", \"/book\")"));
        let found = errors(&program);
        assert_eq!(found.len(), 1, "{alias}: {found:#?}");
        let (code, message, hint) = &found[0];
        assert_eq!(*code, "E0743", "{alias}: {found:#?}");
        assert_eq!(
            message,
            &format!("this page refuses the request with status 409 and also moves the browser on with `{alias}.redirect_page`; a refusal page stays where it is"),
            "{alias}"
        );
        assert_eq!(
            hint.as_deref(),
            Some("return the refusal without the move, or the move without a status: `return status 409 \"<h1>...</h1>\"` stays, and a page from `redirect_page` returned with no status moves the browser on"),
            "{alias}"
        );
    }
}

#[test]
fn a_redirect_page_named_in_the_import_is_refused_too() {
    let program = "import \"std:ui\" use redirect_page\n\ntype Booking:\n    seats: Int\n\ntraces: none\n\nserver tickets:\n    route POST \"/book\" form Booking -> html:\n        return status 422 redirect_page(\"en\", \"Booked\", \"/book\")\n";
    let found = errors(program);
    assert_eq!(found.iter().map(|(code, ..)| *code).collect::<Vec<_>>(), ["E0743"], "{found:#?}");
    assert!(found[0].1.contains("status 422") && found[0].1.contains("`redirect_page`"), "{found:#?}");
}

#[test]
fn a_move_without_a_status_and_a_refusal_without_a_move_compile() {
    let moved = booking("ui", "            return ui.redirect_page(\"en\", \"Booked\", \"/book\")");
    let refused = booking("ui", "            return status 422 \"<h1>Choose at most four seats</h1>\"");
    let drawn = booking("ui", "            return status 422 ui.page(\"Too many seats\", [ui.text(\"Choose at most four seats\")])");
    for program in [moved, refused, drawn] {
        assert_eq!(errors(&program), [], "{program}");
    }
}

/// A page built some other way is the servers' to refuse when it is sent
/// (`an_html_route_refuses_with_its_status_on_both_servers`).
#[test]
fn a_redirect_page_held_in_a_name_is_left_to_the_servers() {
    let program = booking("ui", "            moved = ui.redirect_page(\"en\", \"Booked\", \"/book\")\n            return status 409 moved");
    assert_eq!(errors(&program), [], "{program}");
}

/// The call is known by what it calls: a function of the program's own
/// named `redirect_page` is any page.
#[test]
fn a_function_of_your_own_named_redirect_page_is_not_refused() {
    let program = "type Booking:\n    seats: Int\n\ncalc redirect_page(language: String, title: String, destination: String) -> String:\n    return \"<h1>\" + title + \"</h1>\"\n\ntraces: none\n\nserver tickets:\n    route POST \"/book\" form Booking -> html:\n        return status 409 redirect_page(\"en\", \"Booked\", \"/book\")\n";
    assert_eq!(errors(program), [], "{program}");
}

/// A status that does not refuse is the error already given for any page.
#[test]
fn a_redirect_status_with_a_redirect_page_is_told_to_drop_the_status() {
    let program = booking("ui", "            return status 303 ui.redirect_page(\"en\", \"Booked\", \"/book\")");
    let found = errors(&program);
    assert_eq!(found.iter().map(|(code, ..)| *code).collect::<Vec<_>>(), ["E0740"], "{found:#?}");
}
