# A refused request's run says why, on both servers

Readiness item 399, specified by Desktop. Both servers' halves are in this one change.

## What was wrong

Since #1302, a request whose path, query or body is refused is a run on both servers. Its trace held only `route.request`, so a reader could not tell a refused request from one whose handler never wrote anything.

## What changed

- **One definition.** `corvid_runtime::refused_request::record_refused_request` writes the host event `request.refused` as the run's last event. Its payload is exactly `{"status", "error"}`: the answer's status, and the public error code its body carries (`invalid_body`, `invalid_query`, `invalid_path_param`, `invalid_json`, ...). It reads the code from the body actually sent, so the event cannot disagree with the answer. It holds no detail text, field name or sent value, so a refused secret or a person's data never reaches a trace. A unit test holds that.
- **The built server.** The route runner calls it in `answer_refused_text`, which every 400 refusal goes through (`bad_request`, `answer_refused`, `answer_refused_input` and `answer_refused_with_rules`). It records only once the run has been announced; a request refused before that has no run.
- **`corvid serve`.** `run_route::refused_in_run` calls it for a 400 answered in a run before its handler or action started. It reads the body it is about to send and sends it unchanged.
  - A route calls it after `answer_in_run`, when the handler never started.
  - An action calls it where its input is refused (`actions.rs`). Since Desktop's #1305, that is inside the run.
- **Order.** The event comes after `route.request`, and after `webhook.verified` when there is one.

## Scope

Only 400 refusals are recorded, on both servers. Other refusals are left out for now:

- 401 and 403 for a caller: since #1303, a refused caller's request is not a run.
- 413 and 415 for an upload or a media type.


## Tests

- **Changed: `a_refused_request_is_a_run_on_both_servers.rs`** now expects each refused request's run to end with `request.refused` and its code, on both servers.
  - Without the two calls: it failed.
  - With them: it passes.
- **Changed: the action test in the same file** expects each refused call's run to end with `request.refused` and the code its answer carries, on both servers.
- **Changed: `a_verified_webhook_answers_alike_on_both_servers.rs`** expects the signed delivery refused for its body to end with `request.refused` `invalid_body`, after `webhook.verified`.
- **New: two unit tests.** One checks that the payload holds the status and code and nothing that was sent; the other that an answer with no code records nothing.
- **Ran and passed:**
  - `a_refused_webhook_delivery_is_recorded_in_a_bounded_day_record`
  - `native_routes` (30)
  - `serve_request_traces`
  - `serve_refusals_in_words`, `serve_smoke` (35), `a_refusal_says_one_sentence_on_both_servers`
  - `corvid-runtime --lib` (1019)
- **Not tested:** Windows.

No answer under `corvid serve` changed: only its trace gained the event.
