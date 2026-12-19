# A built server carries action calls on its live socket

Issue #957, slice 3 of [live routes in a built server](../docs/proposals/live-routes-in-a-built-server.md), on #1016. With it, a built server serves every `live` route `corvid serve` serves.

Under `corvid serve`, a page that opens the live socket with `corvid.live.v2` calls the program's actions over it. A built server refused, at build, any program with both a `live` route and an action, because its socket could not carry the calls. Now it does, as serve does.

## How it works

- **One answer for an action.** A `call` frame becomes the request `POST /actions/<name>` would be, and the server answers it with `handle_app`, the function that answers that endpoint. The request carries the opening's cookie, origin and host, the frame's input and its CSRF token. The status, the body and the `Corvid-Run` header become the `action_result` frame. This mirrors serve, which calls its own `answer_action`.
- **What a frame cannot do.** A frame never supplies cookies, a caller, a grant or forwarding headers. The server marks the request as a live call with a request extension, which no client can set, and the runner records the action's surface as `live`, as serve records it.
- **A form's returned error.** When a form call's action returns its declared error, serve adds `form_error`, the text a page shows. The built server asks the runner (`CORVID_LIVE_FORM_ERROR`), which words it with `browser_answers::returned_error_detail`, serve's own function.
- **The rules around calls,** as serve has them: calls run side by side, up to 32 at once (`too_many_calls` beyond). Call numbers must rise. If the session changes while calls are running, the socket closes with 1008. A reply is sent only if no session change is waiting.
- **The refusals** (unknown action, streaming action, oversized input, invalid token) moved from serve into `corvid_runtime::live_socket`, so both servers word them from one copy.

## Decisions

- **The template keeps a copy of the refusal frame's shape.** The generated server cannot depend on Corvid's crates. The copy is marked, and `built_server_live` compares both servers' refusals byte for byte.
- **The form error is a runner question,** not text in the template. That costs one more process, and only for a form call whose action returned an error.

## Tested

- `built_server_live`, on both servers, byte for byte (19 frames). Its new part opens a socket for actions and:
  - subscribes;
  - calls an action with JSON (the reply and the change it commits, kept sorted because their order may differ);
  - calls it with a form when it returns its declared error (`form_error`);
  - calls an action that does not exist;
  - calls without a CSRF token (403).
- `cargo check --workspace --all-targets`; `live_runner_exports` (7); serve's live unit tests (17).
- The build-refusal test in `native_routes` is removed, because nothing it refused is refused now.

## Not tested

- On the built server:
  - more than 32 calls at once;
  - a session that changes while a call runs;
  - a streaming action;
  - an oversized input.

  Each follows serve's rule in the template, but no test drives them.
