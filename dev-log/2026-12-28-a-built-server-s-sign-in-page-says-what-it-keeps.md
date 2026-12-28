# A built server's sign-in page says what it keeps

2026-12-28. Readiness 742, a wrong result an AI tester found on `nightly-2026-12-28-9d7c412`.

## What was wrong

Started with `CORVID_SERVE_STATE=memory` and `--dev-sign-in`, the built server's `/auth/dev` page said the users and sessions it makes "are kept in /tmp/corvid-main_server-<pid>/dev-sign-in.sqlite and survive a restart". They do not: a built server that keeps nothing still opens that file, so its processes share what the page makes while it runs, and removes the directory when it stops. The tester signed in, restarted the server, and the same cookie was refused. The server's own start warning said the opposite of its page, and `corvid serve` in the same state said they end when it stops.

## What changed

- `DevSignIn::kept_after_stop()` in `corvid_runtime::sign_in::context` says where the page's users and sessions outlive the server: the store, unless the server keeps nothing. The page (`sign_in::dev::page`), the built server's start warning (`check_dev_sign_in`) and `corvid serve`'s start warning all read it. The warning had its own copy of the check; that copy is gone.

## Decisions

- **One function on the type, not a second argument to the sentence.** `kept_where` already makes the sentence from where things are kept. What was wrong was the place handed to it, so the fix is the one answer to "where are they kept after a stop", next to the store it is about.
- **`corvid serve` reads it too.** It has no store under `CORVID_SERVE_STATE=memory`, so its answers were already right; its start warning now reads `kept_after_stop()` as well (Desktop agreed, its file), so the page and both servers' warnings come from the one place, and the test holds all three.

## Tested

- `a_server_that_keeps_nothing_says_its_sign_ins_end_when_it_stops` (new): passes on both servers. With the page's old line put back it fails on the built server, with the tester's exact sentence naming the temporary file.
- `a_built_server_signs_in_for_development` and `serve_dev_sign_in`: 9 and 9 pass.
- The runtime's `sign_in` unit tests: 52 pass.
- `cargo check --workspace --all-targets`: clean.

## Not tested

- Windows and Linux: run on macOS only. CI runs both.
- The tester's own steps by hand (`curl` against a built server started with `CORVID_SERVE_STATE=memory`); the test does the same request.
