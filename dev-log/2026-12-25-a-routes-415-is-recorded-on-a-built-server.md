# A route's 415 is recorded on a built server

Market-readiness item 429, the built server's half. The `corvid serve` half is #1330.

## What was wrong

A built server refused a form route's request in another media type with 415, in the generated server, before any runner existed. So no run recorded it. `corvid serve` answers it inside the run, when it reads the body, and records `request.refused`.

## What changed

- The generated server (`server_render.rs`) no longer answers the 415. It hands a form route's runner a line with the request's media type before the body, as it already does for an upload.
- The runner reads that line when it reads a form body (`route_runner_exports::refuse_a_form_of_another_media_type`). It answers any type other than `application/x-www-form-urlencoded` with 415 through `answer_refused_envelope` (#1328), which records the refusal in the run. That is the same place in the request as on `corvid serve`: after the path and the query, when the body is read.
- The words are one constant both servers can use, `corvid_public_json::action_input_refusals::EXPECTED_FORM_MEDIA_TYPE`, next to the action's `EXPECTED_MEDIA_TYPES`. `corvid serve`'s `run_route.rs` still writes the same words as a literal. It is in Desktop's area, so Desktop has been told.

## Tested

- `a_refused_request_is_a_run_on_both_servers` with #1330's cases and `BUILT_ANSWERS_BEFORE_ITS_RUN` emptied: all 5 tests pass. Without this change, `a_routes_every_refusal_says_why_in_its_run` fails.
- The built-server form tests and the other suites listed in the pull request.

## Not changed

- The 413s: both servers answer them before any run, so there is nothing to record. The generated server now says them in `corvid_driver::request_limits`' words (`BODY_TOO_LARGE_ERROR`, `_DETAIL`), not as literals of its own.
