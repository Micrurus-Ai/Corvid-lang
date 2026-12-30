# A starter form sends each input as its type

## What it is

Item 1004. The starter's page passed the text of every box to the typed client. Any action with a `Bool`, a choice, a list, a map or a record gave a project that did not compile. Found while putting such records in the app that CI compiles a starter for.

## Decisions

- **The form gives text, and the page makes the value.** `call={(v) => api.find(v.only_gifts === "true", ...)}` is plain TypeScript the developer owns, and a changed type fails to compile on that line. A form that made the values itself would hide that.
- **JSON for what has no simple control.** Boxes for a nested record or a list's items are a form builder's work, and this page is a start to edit. The form reads the JSON before it sends, and says beside the box when it cannot.
- **A number must be filled in.** Empty text would become `0`.
- **An `Option<Bool>` has three answers,** so it is a list to choose from and not a checkbox. An `Option<String>` left empty is `None`, not empty text.
- **An action that takes a file gets a sentence, not a form.** An action's input is sent as JSON, where a file would arrive as `{}`.

## The starter had never worked in a browser

An automated review asked for the browser check that `AGENTS.md` requires. The first run, following the starter's README, found that the browser blocked every call: the page was on one port and `corvid serve` on another, and the server allows no other address. The starter had only ever been compiled.

- **The development server passes the calls on,** so the browser sees one address and the session's cookie works. Letting `corvid serve` allow other addresses was considered. Who may call an app from elsewhere is a policy its source must declare, and that needs its own design.
- **`VITE_CORVID_BACKEND` keeps its name.** The development server reads it now, not the page.
- **What the review asked about was missing too:** a result was not announced, the sentence under a box was part of the box's name, every button was called "Run", and a long answer could widen the page.

## The three tiers

The controls come from the types the program declares. Rules such as `between(1, 9)` are in the contract too and are not on the form yet: the server refuses such a value, and the form shows its answer.

## Tested

On Windows:

- `form_input.rs`, each type's control and value. The form's own tests, on React 18 and 19.
- `scripts/verify_react_package.py`, which CI runs, compiles a starter for `sdk/typescript/client/test/inputs.cor`. It fails with the command as it was.
- By hand, what the page sends for that app, posted to `corvid serve` and a built server.
- `corvid-abi`, and the command's tests that use a generated client.
- `scripts/verify_the_starter_in_a_browser.py`, in Chrome: the starter run as its README says, a form filled in and sent with the keyboard alone, names, live regions, focus at 3:1, text at 4.5:1, and a phone's width, in light and dark. With the starter as it was, 10 of its 12 checks fail.

## Not tested

- Signing in through the starter, and the built page behind one address with the server.
- A screen reader. The browser's accessibility tree stands in for one.
- Linux, until the pull request's own run.

## Found and not fixed here

- The generated clients cannot send a file to an action.
- The form does not hold a declared rule before sending.
