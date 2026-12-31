# The React package is built and checked

## What it is

`@corvid-lang/react` packed its TypeScript source, and nothing checked it. It now packs built JavaScript with its types, the license and a README with a quick start, as `@corvid-lang/client` does. This is the first part of readiness item 508; the release does not publish it yet.

`scripts/verify_react_package.py` packs it and checks the list of files. It writes the starter with `corvid generate frontend`, installs the two packed files there, builds it, sees that a wrong prop is refused, and renders two components in Node. CI runs it in the market watchlist job.

## Decisions

- **The starter is the test project.** It is what depends on the package, and no check had ever installed and built it.
- **It asks for one exact version of the client.** It asked for any. The two are written together, and a mismatch would show only in a person's browser.
- **It is built with the client beside it.** The client is a development dependency by folder, so the package is checked against this repository's client, not a published one.
- **One way to build and pack.** The client's check and this one share it.

## Found on the way

- No workflow ran the hooks' own six tests. The new check runs them.
- The client's README said that an action's returned `Err` is thrown. It is returned. The README also names `refused` now.
- Task codes were in the comments of the files the package ships. They are gone from the React package.

## Tested

On Windows, with Node 25: `verify_react_package.py` and `verify_client_package.py`; the tests of `corvid-abi`; the README's example, type-checked against the installed package; the starter's install steps, followed as written.

## Not tested

- Linux, until the pull request's own run.
- The starter in a browser, or against a running app.
- A publish. The release publishes only the client.
