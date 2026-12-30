# A TypeScript client compiles whatever a name is

## What it is

Found while calling a small app by hand after #1637: its action took a parameter named `new`, and the generated `api.ts` did not compile. The same held for a route's path segment named `class`, for an action named `client`, `constructor`, or `logout` in an app with sign-in, and, in the starter, for a field whose JSON key is not a plain name.

## Decisions

- **An underscore after the name, as in the Python client.** One habit serves both languages. Refusing the program was considered: the name is right in Corvid, and the author of the app may not be the one who writes the TypeScript.
- **What is sent does not change.** The renamed parameter is sent under the name the program declares, and the renamed method calls the action by its own name.
- **No two names meet.** Beside a parameter `class_`, `class` becomes `class__`. The Python client refuses that program instead, and says why.
- **One file decides names** (`ts_names.rs`), and the client and the starter both ask it. The starter calls the client's methods, so a second copy of the rule would drift.

## The three tiers

One action, called from Corvid, a page, an assistant or a TypeScript program, keeps the one name its author gave it. Only what a language cannot spell is written differently, and only there.

## Tested

On Windows:

- `scripts/verify_react_package.py`, which CI runs, now also writes a starter for `sdk/typescript/client/test/names.cor`, type-checks it on the packed packages, and compares what each call sends with what the app declares. It fails with the client as it was before.
- `corvid-abi`, with mypy and pyright, and the command's tests that use a generated client.

## Not tested

- Linux, until the pull request's own run.
- The starter in a browser.

## Found and not fixed here

A public record named as something `api.ts` itself uses (`Page`, `Api`, `Routes`) still gives a client that does not compile. The Python client refuses such a name.
