# The live connection's tests run on every change

Found by the session that fixed #1739: `sdk/typescript/client/test/live.mjs`, the live connection's own tests, was run by no CI job.

## What was wrong

- **No job ran `live.mjs`,** nor `scripts/verify_generated_live_client.py`, which drives a live page and a generated client in a browser and is the proof the proof matrix names for shared actions.
- **The browser check had stopped working.** It compared each script in `sdk/typescript/client/browser/` with what the client compiles to, and failed on `returned-error.js`, which is written by hand.
- **A page's copy had fallen behind.** `browser/errors.js` is compiled from `src/errors.ts`. #1554 added `CorvidError.refused` to the source and not to the copy, so a live page's own `CorvidError` had no `refused`.

## Decisions

- **The comparison is made in one place,** `scripts/verify_client_package.py`, which CI ran already and which builds the client with the TypeScript version it pins. The browser check no longer makes it. The one script written by hand is named there; a test in `page_forms.rs` holds it to the client's rule.
- **The live connection's tests run there too,** on the same build.
- **The browser check is a step beside the React starter's,** whose job installs a browser.

## Tested

On Linux (WSL): the package check fails before `errors.js` is brought up to date. After it the comparison passes, and the browser check passes whole in Chromium. `live.mjs` passes on Windows with Node 22, 8 of 8.

## Not tested

The package check from start to end on one machine, before the pull request's own run: this machine's Linux has Node 18, whose test runner cannot run three of the eight tests. The two CI steps themselves.
