# A guide to using Corvid with other languages

[Proposal](../docs/proposals/one-app-for-every-language-and-agent.md), slice 6. Part of issue 1235.

## What it is

[Use Corvid with Python, TypeScript and AI assistants](../docs/guides/other-languages.md) shows each way to call another language from Corvid, and each way to use a Corvid app from one. What works today has three new rows: calling Python, the Python client, the TypeScript client.

## Decisions

- **No new tour.** `corvid tour --topic shared-actions` shows the one thing the demo adds up to, and the demo needs Python and files a tour does not carry. The catalog entry links the example and the guide.
- **The TypeScript client is Preview.** It works, but `@corvid/client` is not on npm, so nobody can install it by name.

## Found on the way

- The Python guide said an exception in Python becomes an `Err`. It stops the run, even when the function is declared to return a `Result`. The guide now says so, and the widening is proposed for the readiness list.
- The same guide ended with a row saying `import python` was still to come. Removed.
- `npm view @corvid/client` answers 404. Proposed for the readiness list; publishing is the owner's decision.

## Tested

- The launch checks on a pull request, and `book_snippets_compile`, which compiles the guide's example.
- By hand: a Python exception, with and without a declared `Result`, and a wrong return type.

## Not tested

- The guide followed step by step by someone new to Corvid. The test compiles its Corvid example, and its shell commands were not run in order from the page.
