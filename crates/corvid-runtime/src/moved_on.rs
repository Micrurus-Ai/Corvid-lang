//! A page that moves the browser on is answered as an HTTP redirect
//! (`docs/proposals/a-saved-form-is-not-sent-twice.md`, slice 3).
//!
//! It lives in the runtime so a built server can answer through the same
//! rule as `corvid serve`
//! (`docs/proposals/page-scripts-in-a-built-server.md`).
//!
//! `ui.redirect_page` answers a document that sends a browser to another
//! address. A browser follows it; a program posting the same form got
//! `200` and some HTML where it expected `303 See Other` and a `Location`.
//! The document carries a mark, and `corvid serve` answers a marked
//! document with `303` and its destination in `Location`. The document is
//! still the body, for a reader with no redirects.
//!
//! Only an address of this application is sent in `Location`. A
//! destination on another site stays a document: a redirect header to an
//! address the program computed is how a server becomes someone else's
//! way of sending people anywhere.

/// What `std:ui` writes on the `meta` element of a page that moves on.
const MARK: &str = " data-corvid-moved>";
const REFRESH: &str = "<meta http-equiv=\"refresh\" content=\"0;url=";

/// Where `document` moves the browser on to, when it is a page made by
/// `ui.redirect_page` whose destination is an address of this application.
pub fn destination(document: &str) -> Option<String> {
    let address = moves_on_to(document)?;
    let own = address.starts_with('/') && !address.starts_with("//") && !address.contains('\\') && !address.chars().any(char::is_control);
    own.then_some(address)
}

/// Where `document` moves the browser on to, when it is a page made by
/// `ui.redirect_page`, to an address of this application or any other.
/// A refusal page is never one (`crate::page_answer`).
pub fn moves_on_to(document: &str) -> Option<String> {
    let after = &document[document.find(REFRESH)? + REFRESH.len()..];
    let (written, rest) = after.split_once('"')?;
    if !rest.starts_with(MARK) {
        return None;
    }
    // The address was written into an attribute; read it back as it was.
    Some(written.replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"))
}

#[cfg(test)]
mod tests {
    use super::destination;

    fn page(written: &str, marked: bool) -> String {
        let mark = if marked { " data-corvid-moved" } else { "" };
        format!("<!doctype html><html><head><meta http-equiv=\"refresh\" content=\"0;url={written}\"{mark}></head><body></body></html>")
    }

    #[test]
    fn a_marked_page_gives_its_destination_as_it_was_written() {
        assert_eq!(destination(&page("/search?term=owls&amp;limit=5", true)).as_deref(), Some("/search?term=owls&limit=5"));
        assert_eq!(destination(&page("/", true)).as_deref(), Some("/"));
    }

    #[test]
    fn only_a_marked_page_and_only_an_address_of_this_application() {
        // A refresh an author wrote by hand is their page, not a redirect.
        assert_eq!(destination(&page("/search", false)), None);
        assert_eq!(destination("<html><head></head><body>no refresh</body></html>"), None);
        // Another site, in any spelling, is never sent in a header.
        for elsewhere in ["https://example.com/", "//example.com/", "/\\example.com", "javascript:alert(1)", "search"] {
            assert_eq!(destination(&page(elsewhere, true)), None, "{elsewhere}");
        }
    }
}
