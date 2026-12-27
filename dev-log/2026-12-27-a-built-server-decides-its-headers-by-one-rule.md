# A built server decides its headers by one rule

**What.** Slice 2 of [the two servers send the same headers](../docs/proposals/the-two-servers-send-the-same-headers.md), the built server's half of readiness 671. `corvid_runtime::answer_headers` holds the rules both servers will call:
- `is_private(made, signed_in)` and `carries_sign_in`, for whether an answer is one person's;
- `compresses(private, content_type)` and `SMALLEST_COMPRESSED`, for whether it is compressed;
- `PRIVATE` and `REQUEST_ID`.

Like `asset_cache`, the module is written into each built server as text (`ANSWER_HEADERS_SOURCE`), because a built server cannot depend on the runtime.

**How, on the built server.**
- A middleware, `decide_answer_headers`, reads whether the request carries a sign-in. When the program made the answer, and not `fixed_file`, which now marks its answers, it sets `private, no-store` unless the program set a cache rule. It also marks the answer private for the compression layer.
- The compression layer compresses through `answer_headers::compresses`, above `SMALLEST_COMPRESSED` bytes.
- `complete` sends `connection: close` only on the last answer before `max_requests`. `maybe_shutdown` now says whether it stopped the server.
- The router's `method_not_allowed_fallback` answers a fixed path's other methods through `method_not_allowed`, with `allow` and the failure body.
- The request id's header is named by `answer_headers::REQUEST_ID` everywhere the server writes it.
- `activity_feed::CACHE_CONTROL` is now `answer_headers::PRIVATE`, one constant.

**A decision made on the way.** "Signed in" means the request carries a sign-in, not that the sign-in is still good. An answer to a caller whose session has just ended is kept out of caches too. This costs nothing and cannot leak, and both servers can decide it from the request alone, the same way, without asking their session stores.

**After Desktop's review.**
- Every answer now names its request. A fixed file, the contract and the API document did not go through `complete`, so they had no id. The middleware now gives one to any answer without it.
- The page stream script is marked as a fixed file, since it is the same for everyone.
- The proposal now says that a run receipt and its reads are one caller's whoever asks.

**Two tests hold one header on the built server alone for now.** `native_routes`' "Sent for approval" page and `a_run_receipt_is_given_alike_on_both_servers`' row "a stream's call with a key" are both answers to a signed-in caller. `corvid serve` does not mark either private yet, so for those rows each test asserts the private header on the built server and compares the rest of the answer. Desktop removes the exception when its half lands.

**Found on the way.** Every answer of a built server carried `connection: close`, so each request opened a new connection. Behind a proxy that does not pool connections, that is a TLS handshake per request. It is fixed here (rule 5).

## Tested

- `corvid-runtime` `answer_headers` unit tests: 7 passed, including that the module can be written into a built server and that the feed's constant is the shared one.
- `a_built_server_decides_its_headers_by_the_shared_rule`. It covers a signed-in page that is private and not compressed, a public page that is compressed, a signed-in asset that is compressed and keeps its cache rule, the approvals, a connection that carries two requests, and an asset's `405` with `allow` and a JSON body. Seen failing with `main`'s server template, and passing with this change.
- `the_two_servers_send_the_same_headers`, the comparison of both servers, is written and `#[ignore]`d until `corvid serve`'s half is built (Desktop).
- Built-server tests that passed after the change:
  - `a_built_server_compiles_without_warnings`, which caught the unused `REQUEST_ID` first;
  - `a_built_server_says_which_methods_a_path_allows`;
  - `a_built_server_serves_assets` (2);
  - `a_built_server_answers_head`;
  - `a_built_server_sends_every_page_script`;
  - `a_built_server_opens_no_cross_origin_access`;
  - `the_starter_board_serves_from_both_servers`;
  - `a_built_server_answers_approvals_for_a_program_that_holds_none`.

- After the review fixes: `native_routes` 29 tests, `a_run_receipt_is_given_alike_on_both_servers`, `the_two_servers_send_the_same_headers` (the built server's test, which now asserts request ids on an asset, the API document and a JSON answer, and a compressed page script for a signed-in caller), `a_built_server_compiles_without_warnings`, `a_built_server_serves_assets` and `a_built_server_says_which_methods_a_path_allows`.
- Before them, every both-servers and built-server test file: 49 of 50 passed, and the one that failed is the run receipt row above.

## Not tested

- The rest of the CLI's built-server tests, here. `full-ci` runs them.
- A built server behind a real proxy.
- The held action's `location` on a page (rule 2), which is `corvid serve`'s half. The built server already sends it.
