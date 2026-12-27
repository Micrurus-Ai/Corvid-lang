# `corvid serve` sends the headers a built server does

**What.** Slice 3 of [the two servers send the same headers](../docs/proposals/the-two-servers-send-the-same-headers.md), `corvid serve`'s half of readiness 671. It is stacked on the built server's half (#1492).

**State when this entry was written: the code is written and has not been compiled.** The build machine's disk fell under the limit the sessions share before the first build with these changes could run. See "Not tested".

**How, on `corvid serve`.**
- `serve_cmd/answer_headers.rs` holds no rule. A middleware reads whether the request carries a sign-in (`answer_headers::carries_sign_in`, with the session cookie's name from `route_policy::SESSION_COOKIE`) and whether the answer is a fixed file, asks `answer_headers::is_private`, and sets `answer_headers::PRIVATE` unless the answer already carries a `Cache-Control`. It marks the answer for the compression layer.
- The compression layer is tower-http's, as in the server `corvid build` writes, set up the same way: `SizeAbove(SMALLEST_COMPRESSED).and(a predicate that asks answer_headers::compresses)`, with the same four algorithms (`compression-full`).
- `browser_asset` marks its answers as fixed files, so an asset, the page script, Corvid's look and the icon keep their own cache rule and are compressed whoever asks.
- `serve_cmd/request_log.rs` names every request with `corvid_runtime::request_id::next()`, puts the id on the answer in `answer_headers::REQUEST_ID`, and writes it as `request_id` in the access log's line.
- `browser_form::page_answer` keeps the headers the action's answer carried, so the "Sent for approval" page has the action's `Location`. A place the page itself sends the browser wins.

**Decisions.**
- *The request's id.* `corvid serve` had none. A built server makes its own inside the server `corvid build` writes, a file of the native session's. The id's form now lives in `corvid_runtime::request_id`, which uses only the standard library so it can be written into a built server as `answer_headers` is. Until it is, the built server's copy stays, and `the_two_servers_send_the_same_headers` holds both servers' ids to `request_id::well_formed`, so the two cannot drift unseen.
- *A run's answers stay marked.* The proposal says the rule replaces both servers' lists. `action_runs::private` is kept, with the shared constant, because a run started by a caller with no sign-in is still one caller's answer, the built server still marks it, and `a_run_receipt_is_given_alike_on_both_servers` compares it. The activity feed keeps its mark, which the proposal names.
- *The access log moved first.* `serve_cmd.rs` composes the server; the access log's line was a concern of its own in it. It moved to `request_log.rs` in a commit of its own before the feature.

**Seen failing first.** `the_two_servers_send_the_same_headers`, run with `corvid serve` as it was: `corvid serve and the built server differ on 17 of 17 answers`, 1 failed in 520.57s. `corvid serve` sent no `x-corvid-request-id`, no `cache-control: private, no-store` on a signed-in answer, no `content-encoding` or `vary: accept-encoding`, and no `location` on the "Sent for approval" page.

**Found on the way.**
- A built server left `x-corvid-request-id` off its fixed files and its contract (an asset, the page script, `/.well-known/corvid`), against rule 3. Reported to the native session, which fixed it in #1492; the comparison holds every row to the id.
- The script a page that streams loads (`/.well-known/corvid/stream.js`) was answered as the program's own answer on both servers, so signed in it was private and never compressed. Both servers now mark it a fixed file.
- The proposal's rule 1 now says a run's receipt, status, progress and cancel are private whoever asks, which is what both servers do.
- `Vary: accept-encoding` is on every answer that is compressed when asked, whether the request asked or not. The reference and the release record say so.

## Tested

- `the_two_servers_send_the_same_headers` before the change: failed on all 17 rows, as above.

## Not tested

- Everything else. With `corvid serve`'s half in place, nothing has been compiled or run: not the unit tests in `answer_headers.rs`, `request_log.rs` and `request_id.rs`, not `the_two_servers_send_the_same_headers`, not `corvid_serve_decides_its_headers_by_the_shared_rule`, not the five `*_alike_on_both_servers` tests that gained the header comparison, not `serve_smoke` or any other serve test, not `cargo check --workspace --tests`. The pull request stays a draft until they run.
