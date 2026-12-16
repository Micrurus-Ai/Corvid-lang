# A built server shows a browser a page when a request fails

**Status:** proposed 2026-12-16 by the Mac session. No grammar change. Market readiness item 18a, issue [#676](https://github.com/Micrurus-Ai/Corvid-lang/issues/676).

## The problem

A person's browser lists `text/html` in `Accept`. Under `corvid serve` that request gets:

- a route's failure as a small page, with the same status and the same words as the JSON, and a link back;
- where to sign in, when nobody is signed in: a redirect to the one provider when a page was being loaded, otherwise a page with a link for each;
- for a form posted to an action: a redirect back to the page it came from when the action ran, and a page when it did not run, returned an error, or waits for approval.

A built server answers every one of these with the JSON body, which the browser shows as raw text. A form posted to an action is refused, `501 page_answers_not_built`. So an application whose pages work under `corvid serve` shows its users braces and quotes once deployed.

The decisions and the pages are in `serve_cmd/browser_form.rs`, written against axum's types, where a built server cannot call them.

## The design

```corvid
type Split:
    people: Int

server shares:
    route GET "/" -> html:
        return "<h1>Shares</h1>"

    route POST "/split" form Split -> html:
        return (100 / body.people).to_string()
```

A person submits the form with `people` empty or `0`. Under both servers they see a page that says what was wrong and offers "Back". Nothing in the program asks for it.

- **One copy, in the runtime.** `corvid_runtime::browser_answers` takes what a server knows about the request as plain text (the method, `Accept`, `Content-Type`, `Referer`, `Host`, the configured public base) and the answer that was about to be sent (its status, its JSON body, whether an action returned a declared error). It gives back the answer a browser should get, or says to send the first one unchanged. It decides:
  - whether the request asked for a page, and whether it is a form;
  - the failure page, the sign-in answer and an action form's answer;
  - the path to go back to, which is only ever a path on this server's own origin;
  - the page's look, the stylesheet every built-in page carries.

  `corvid serve`'s `browser_form.rs` becomes the adapter: it reads the headers, calls this, and builds the axum response. No answer changes.
- **A built server asks its runner.** The generated server holds no page text of its own. When it is about to send a failure to a request that asked for a page, it runs the runner once more in a mode of its own, hands it the request's facts and the answer on standard input, and relays what comes back, as it relays a sign-in answer. This covers the failures the runner made and the ones the server made itself: no such route, a method the route does not take, a run that was stopped for taking too long.
- **A form posted to an action** is answered by the same mode: `303` back on success, the page otherwise. `501 page_answers_not_built` goes away.
- **The cost is on the failing path only.** A request that did not ask for a page, and one that succeeded and is not an action's form, start no second process.
- **Sign-in ways come from the program's `identity`,** which the runner's table already carries.

## Alternatives considered

- **Render the page in the generated server.** It would be faster. Rejected: the generated server is Rust source written out by the build, so the page would be a second copy inside a template, the very drift this rule exists to prevent (the wrapper already takes its exit codes from the runtime for that reason).
- **Have the runner render its own failure as a page.** One process, not two. Rejected as the whole answer: the server makes failures with no runner alive (404, 405, a timeout). Two paths to one page would have to be kept equal. One path is simpler to hold.
- **Leave JSON and document it.** A person using a deployed application would see raw JSON where the same application showed a page during development. That is a degradation, not a narrowing.

## Across the tiers

- **Backend.** A failure is one typed answer, `{error, detail}` with a status. Nothing new is recorded.
- **Interface.** The person gets a readable page and a way back with no code from the developer, from the same renderer under both servers.
- **AI.** An assistant never asks for `text/html`, so it keeps receiving the typed JSON. The page says only what the JSON said, so nothing reaches a person that an assistant could not also read.

## Slices

- [x] **One copy of the browser's answers.** Done 2026-12-16. `browser_answers` and `page_look` in the runtime; `browser_form.rs`, `own_origin.rs` and `browser_asset.rs` adapt. Serve's page tests pass with no test changed.
- [x] **A built server gives them.** Done 2026-12-16. The runner's mode (`CORVID_BROWSER_ANSWER`), the server's layer that asks it, and `501 page_answers_not_built` removed for an action's form. The server sends the stylesheet the pages link. `a_browser_is_answered_alike_by_both_servers` sends the requests of `serve_failure_pages`, and an action's form, to both servers and compares each answer whole.

## Out of scope

- A page the program itself answers (an `html` route) is sent by a built server as the handler wrote it. `corvid serve` adds Corvid's look and the values the page declares (`ui.accent`, `ui.corners`, `ui.typeface`) to a page that brings no styling of its own. Filed: [backend and AI roadmap](../backend-ai-roadmap.md), "A built server's own pages carry no look".

- The approver's page (`/__approvals` for a browser) in a built server: it comes with approvals there ([native callers](native-callers.md)), on top of this.
- Pages a program's own `form_for` and `button_for` render after a post: refused at build today, by name, and they stay so here.
