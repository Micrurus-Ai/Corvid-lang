### A built server answers a browser with a page

**Why.** A person's browser lists `text/html`. Under `corvid serve` a failed request then gets a small page, nobody signed in is shown where to sign in, and a form posted to an action goes back to its page or is shown what happened. A built server sent the JSON, which a browser shows as raw text, and refused an action's form with `501 page_answers_not_built` (issue #676, market readiness item 18a). The answers moved into the runtime in the step before this; this step makes the built server give them (`docs/proposals/failure-pages-in-a-built-server.md`).

**What changed.**
- `corvid_runtime::browser_answers::for_browser` is the whole decision: what the request's headers said and the answer about to be sent go in, the browser's answer or "send it as it is" comes out. It calls the functions `corvid serve` calls, in the order it calls them.
- The route runner has a mode for it (`CORVID_BROWSER_ANSWER=1`, `ffi_bridge/browser_answer_exports.rs`): one line of JSON in, one line out. The ways to sign in and the public address come from the sign-in context, the one signing in uses.
- The generated server has one layer, `browser_pages`. It holds no page text. For a request that lists `text/html`, when the answer is a failure or answers an action, it runs the runner in that mode and sends what comes back, keeping the first answer's headers (the request's id, the run, a cookie). This covers the failures the server makes itself: no such path, a method the path does not take, a handler stopped for taking too long.
- An action's form is no longer refused. The runner says on standard error when the action returned a declared error (`RETURNED_ERROR_LINE`), because that answer's status is `200` and only that line tells a form to show the error, not go back.
- The server sends the stylesheet at `page_look::LOOK_PATH`, which the pages link. It did not before.

**Decisions.**
- *A layer, not a change at each place an answer is made.* The server makes failures in a dozen places. One layer after them, as `corvid serve` has one middleware, cannot miss one.
- *The cost is on the failing path.* A request that did not list `text/html`, and one that succeeded and is not an action's call, starts no second process. An action called by a page's script that lists `text/html` and succeeds does start one, to be told to send the answer as it is; a script's `fetch` lists `*/*` and starts none.
- *When the runner cannot be asked, the first answer is sent* and the reason is logged (`browser_answer_failed`). The failure the request already had is still true; replacing it with a different failure would hide it.
- *`corvid serve` keeps its own adapter.* It reads an answer's body only once it knows a page will show it, which the one function cannot do for it. The comment on `for_browser` says so, and the test below holds the two equal.
- *The log.* The request's line names the first answer's status. When the browser is sent another (`303` back to its page, or to sign in), a `corvid.server.browser_answer` line with the request's id says so.

**Found and filed.** A built server sends an `html` route's page as the handler wrote it; `corvid serve` adds Corvid's look and the values the page declares. Listed on the backend and AI roadmap as "A built server's own pages carry no look".

**Three tiers.** The backend's failure stays one typed answer. The interface gets the page with no code from the developer, from one renderer under both servers. An assistant never lists `text/html` and keeps the typed JSON; the page says only what the JSON said.

**Tested.** `a_browser_is_answered_alike_by_both_servers` (`crates/corvid-cli/tests/native_routes.rs`) sends 21 requests to `corvid serve` and to the built server of one program and compares status, content type, `Location` and body: the requests of `serve_failure_pages`, a failure reached from another site, nobody signed in loading a page and posting a form, an action's form that ran, returned an error, failed, was refused and had nobody signed in, successes, and callers that did not ask for a page. It also compares the stylesheet. Unit tests in `browser_answers` hold `for_browser`, and one in `page_look` holds that the link names the address.

**Not tested.** No browser was driven; the answers are compared as bytes. The path where the runner cannot be asked (it sends the first answer and logs) has no test. The `corvid.server.browser_answer` log line has no test.
