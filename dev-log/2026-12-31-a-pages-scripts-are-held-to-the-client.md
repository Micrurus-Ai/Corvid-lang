# A page's scripts are held to the client they come from

## What was wrong

- **No job ran `scripts/verify_generated_live_client.py`,** which drives a live page and a generated client in a browser and is the proof the proof matrix names for shared actions.
- **It had stopped working.** It compared each script in `sdk/typescript/client/browser/` with what the client compiles to, and failed on `returned-error.js`, which is written by hand.
- **A page's copy had fallen behind.** `browser/errors.js` is compiled from `src/errors.ts`. #1554 added `CorvidError.refused` to the source and not to the copy, so a live page's own `CorvidError` had no `refused`.

## Decisions

- **The comparison is made in one place,** `scripts/verify_client_package.py`, which CI ran already and which builds the client with the TypeScript version it pins. The browser check no longer makes it. The one script written by hand is named there; a test in `page_forms.rs` holds it to the client's rule.
- **The browser check is a step beside the React starter's,** whose job installs a browser.
- **The live connection's own tests** (`test/live.mjs`), which no job ran either, are added to CI by #1744.

## Tested

On Linux (WSL): the package check stops at the stale `errors.js`, and its comparison passes once that is brought up to date. The browser check passes whole in Chromium.

## Not tested

The new CI step itself, and the last step of the package check, before the pull request's own run: that step needs Node 20, and the Linux here has Node 18.
