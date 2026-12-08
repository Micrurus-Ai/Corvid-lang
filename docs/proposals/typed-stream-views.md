# Render a typed stream in a Corvid view

Status: built for fixed GET routes and local string, record and choice item shapes, and checked in hosted Edge on 2026-12-08 ([run 47971043469](https://github.com/Micrurus-Ai/Corvid-lang/actions/runs/47971043469), `main` at `33ea268c`): the first row is used while the producer is still running, a choice is rendered with its text escaped, an empty stream completes, a failed stream keeps its rows and focus, and cancelling or removing the view closes the connection with no second request. Routes with inputs and imported renderers are the widening filed on the frontend roadmap.

A code-review page should show the first finding while the review is still running. A developer writes an ordinary function for one finding. The same function can render saved findings after a reload.

```corvid
import "std:ui" as ui

type Issue:
    file: String
    message: String

choice ReviewEvent:
    Finding(issue: Issue)
    Finished(summary: String)

fn issue_row(issue: Issue) -> ui.View:
    return ui.text(issue.file + ": " + issue.message)

fn review_row(event: ReviewEvent) -> ui.View:
    return match event:
        Finding(issue) -> issue_row(issue)
        Finished(summary) -> ui.text(summary)

agent review_events() -> Stream<ReviewEvent>:
    yield Finding(Issue("main.cor", "Check this change"))
    yield Finished("Review complete")

traces: none

server review:
    route GET "/review/events" -> json Stream<ReviewEvent>:
        return review_events()

test renders_each_review_event:
    item = Finding(Issue("main.cor", "<unsafe>"))
    assert review_row(item).html.contains("main.cor: &lt;unsafe&gt;")
    assert review_row(Finished("Review complete")).html.contains("Review complete")
```

## Binding

For a declared route returning `Stream<ReviewEvent>`, write `ui.stream("GET /review/events", review_row)`. The method and path identify an existing route using the convention from `form_for`. The compiler looks up its item type and checks the renderer parameter and `ui.View` result. Renaming the route or removing a variant gives the author a source diagnostic. A caller can also use `issue_row` directly with a route returning `Stream<Issue>`.

Start with a GET route without inputs. Extend to path, query and body values using the declared route argument order and existing contract encoding. Keep streamed actions on their declared action path so the same authorization, CSRF checks and approval flow apply. A view adds no assistant permissions. The assistant can consume the underlying typed items through access the app already declares.

## Rendering and lifecycle

Compile the row function and its browser-compatible dependencies once. Decode each chunk using the route's public item shape and render it locally. Report unsupported server-only calls at the renderer's source location. Sending every item back to a rendering endpoint would add a round trip per row. Generating a field table would prevent the developer from choosing a layout or handling variants differently.

Start on explicit activation. Append each row without replacing earlier nodes or moving keyboard focus. Unmounting or cancelling closes the read. A late event from a previous run cannot update the new view. Completion with zero items is valid. On failure or interruption, retain delivered rows and show the terminal state. A fresh invocation that could incur model cost requires a new user action.

## Acceptance

Run `python scripts/verify_stream_renderer.py --cli PATH_TO_CORVID --channel msedge`. The command checks the positive and negative programs, starts the real routes with a controlled loopback provider, and exercises the mounted views in Edge. Omit `--channel msedge` to run the compiler, HTTP and row-rendering checks alone.

- Serve a real route that yields one record and waits on a test-controlled signal. Interact with the first row before releasing the producer. Repeat with the choice renderer above and confirm text escaping in the DOM.
- Complete an empty stream, then fail a separate stream after its first item. Check terminal state, retained rows and focus. Unmount a running view and verify the connection closes and the provider receives no second request.
- Change the declared item type and check that the compiler points to the incompatible renderer. Add a negative case for a server-only dependency. Reuse the route stream events and public JSON mapping.
