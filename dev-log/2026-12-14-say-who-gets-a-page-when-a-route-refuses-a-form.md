### Say who gets a page when a route refuses a form

**Why.** The second AI tester (2026-12-13) reported that a refused form to a route answers JSON, where the browser chapter promises a page (market readiness item 126).

**What was found.** It does not reproduce in a browser. A form a route refuses (a value its types refuse, a missing field, a missing token) already gets a page naming what was refused, with the same status and a link back. The tester posted with `curl`, which does not ask for `text/html`, and a caller that does not ask for a page gets JSON by design. The chapter did not say which caller gets which, so the JSON read as a broken promise.

**What this change does.**
- The browser chapter says a browser gets the page, a program or `curl` gets the same words as JSON, and how to see the page from the command line.
- `serve_failure_pages` gains a test for a form refused before the route runs. The existing tests covered a route that fails while running and a followed link, not a refused value.
- Item 126 is marked with what was found.

**Decision.** *JSON stays the answer for a caller that does not ask for a page.* A program posting a form needs a body it can read; guessing "browser" from the content type alone would hand programs HTML.

**Tested.** The new test: for a wrong value and a missing field, `curl`'s answer is `400` JSON `invalid_form` naming the field, and a browser's is a `400` page with the same words and a link back. Also by hand against a served program, including a signed-in route's missing token (a page saying `csrf validation failed`).

**Not tested.** Nothing in the server changed, so nothing else was run.
