### An approved page is shown as a page

**Why.** A reviewer who approves a request from the approvals page is shown what the request returned. When the request was to a route that answers a page, what it returned is a whole HTML document, and the reviewer saw its markup printed as text: `<!doctype html><html>...`. The second AI tester (2026-12-13) listed it among three messages that do not help (market readiness item 129, the third).

**What this change does.**
- The approve endpoint's answer says `result_kind: "page"` beside `result` when the request was to a route that answers a page. A program reading the answer can tell a document from a sentence.
- The reviewer's page shows such a result as the page it is, in a frame, under "The request ran. It answered with this page:". Any other result is shown as before.

**Decisions.**
- *A frame that can do nothing.* The frame is `sandbox` with nothing allowed: no scripts, no forms, no access to the reviewer's session or the page around it. The document is the application's own, and it is still shown as something to look at, not something to run in a reviewer's signed-in page.
- *The kind is read from the route, not guessed from the text.* A route that returns a string beginning with `<` in JSON is not a page.

**Tested.** `an_approved_page_is_shown_as_a_page` serves a program and approves a request to a page route as a browser (the frame, the text of the page, no markup in a paragraph) and as a program (`result_kind` is `page`), and a request to a route that answers words (no kind, as before). The approvals page's own tests: a page result is carried whole in the frame's `srcdoc`, is not printed as a paragraph, and the heading and the way back are there. Every CLI test file that deals with approvals.

**Not tested.** No browser was opened on the framed page; the frame's look (its height, the document's own styling inside it) was not seen.
