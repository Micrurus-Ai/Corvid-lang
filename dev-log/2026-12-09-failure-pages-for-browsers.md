### A browser is shown a route's failure as a page (market readiness 18)

**Why.** A person who submitted an HTML form to a route that failed saw `{"error":"internal_error","detail":"..."}` as raw text and had to use the back button. Actions already answered a form with a page (`browser_form.rs`); ordinary routes did not, and neither did a link followed to a route that failed or to a path nothing answers.

**What changed.**

- **One layer over every route.** `failures_as_pages` runs for a request that lists `text/html` in `Accept`. A `4xx` or `5xx` answer whose body is JSON becomes a small page with the same status, the words the JSON had, and a link back to the page in `Referer` when that page is this server's own, or to `/`. Headers the failure carried stay.
- **Everything else passes through:** a success, a failure that is already a page, and a caller that did not list `text/html`. A script's `fetch` and command-line clients send `*/*`, so an API client sees no change.
- **One renderer.** The page an action's form gets and this page are built by the same `failure_page`, and the words by the same `refusal_detail`; `page_answer` lost its own copy.

**Design.** The item said "when the request accepts `text/html`". Listing `text/html` is what tells a person's browser from a program, so the rule is on the request and holds for every route, with nothing to declare. The page says what the JSON said and no more: the public failure text is already the safe one, and the full error stays in the server log. A richer development page (the source line, the trace) was left out: it would show more than the public text, which is a privacy choice an author must make in source.

**Narrowed, and filed.** A built server (`corvid build`) still answers a browser's failed request with JSON. The CLI reference says so, and 18a is to give it the same page from the same renderer.

**Three tiers.** Backend: a route's typed failure is declared once. Frontend: the person gets a page and a way back from that one failure, with no error template written. AI: nothing changes for an assistant, which reads the JSON.

**Tested.** A served program with a form route and a JSON route: the form's success is untouched, a run-time failure and a refused input are pages with a link back to the form's page, and `*/*` gets JSON; a followed link to a failing route, a refused path parameter and an unknown path each give a page with the JSON's status and words. Both tests pass with the layer and fail with it taken out (run both ways). Not tested: a failure that sets a cookie keeping it on the page; the sign-in routes' failures in a browser.
