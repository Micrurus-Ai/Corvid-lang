//! The status a route's page is answered with, decided once for every
//! Corvid server (docs/proposals/html-refusal-status.md).
//!
//! A page is answered `200`. A page made by `ui.redirect_page` moves the
//! browser on: `303` and where to (`crate::moved_on`). A page returned with
//! `return status 422 <page>` refuses the request with that status. A
//! refusal never turns into a redirect: a page that does both is not sent,
//! and no `Location` goes out with it.

/// How a page is answered: its status, and where the browser goes next
/// when the page moves it on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageAnswer {
    pub status: u16,
    pub location: Option<String>,
}

/// How `document`, the page a route returned, is answered, given the
/// refusal it was returned with (`refusal`, already held to 400 through
/// 499 by the checker). `Err` says why the page cannot be sent, in words a
/// server prints after "This page could not be shown: ".
pub fn page_answer(refusal: Option<u16>, document: &str) -> Result<PageAnswer, String> {
    match refusal {
        // A page that moves on to another site is no redirect of ours, and
        // still not a refusal: a browser would leave the refusal behind.
        Some(status) => match crate::moved_on::moves_on_to(document) {
            Some(destination) => Err(format!(
                "it refuses the request with status {status} and also moves the browser on to `{destination}`; a refusal page stays where it is, so return the refusal without the move, or the move without a status"
            )),
            None => Ok(PageAnswer { status, location: None }),
        },
        None => Ok(match crate::moved_on::destination(document) {
            Some(destination) => PageAnswer { status: 303, location: Some(destination) },
            None => PageAnswer { status: 200, location: None },
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOVED: &str = "<!doctype html><html><head><meta http-equiv=\"refresh\" content=\"0;url=/seats\" data-corvid-moved></head><body></body></html>";

    #[test]
    fn a_page_is_answered_200_and_a_refusal_with_its_own_status() {
        assert_eq!(page_answer(None, "<h1>Seats available</h1>"), Ok(PageAnswer { status: 200, location: None }));
        assert_eq!(page_answer(Some(422), "<h1>Choose at most four seats</h1>"), Ok(PageAnswer { status: 422, location: None }));
    }

    #[test]
    fn a_page_that_moves_on_is_a_redirect_and_a_refusal_never_is() {
        assert_eq!(crate::moved_on::destination(MOVED).as_deref(), Some("/seats"), "the fixture moves the browser on");
        assert_eq!(page_answer(None, MOVED), Ok(PageAnswer { status: 303, location: Some("/seats".into()) }));
        let refused = page_answer(Some(409), MOVED).expect_err("a refusal that moves on is not sent");
        assert!(refused.contains("status 409") && refused.contains("`/seats`"), "{refused}");
        // Nor one that moves on to another site, which is no redirect.
        let elsewhere = MOVED.replace("/seats", "https://example.com/");
        assert_eq!(page_answer(None, &elsewhere), Ok(PageAnswer { status: 200, location: None }));
        assert!(page_answer(Some(422), &elsewhere).is_err());
    }
}
