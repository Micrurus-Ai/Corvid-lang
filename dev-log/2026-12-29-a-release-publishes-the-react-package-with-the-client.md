# A release publishes the React package with the client

## What it is

`scripts/publish_npm_client.py`, which the release's `npm-client` job runs, published `@corvid-lang/client` alone. It now publishes `@corvid-lang/react` after it. This is the second part of readiness item 508.

Nothing is published by merging this, or by a release, until the owner adds the repository secret `NPM_TOKEN`. That was the client's switch, and it is now the switch for both.

## Decisions

- **The client first.** The React package goes only once npm has the client at the same version, because it cannot be installed without it. A client that could not be published ends the job there.
- **Both are built before either is published.** A React package that does not build would otherwise leave a release with half its packages on npm.
- **It asks for the exact version of the client published with it.** The script writes the release's version there, as it does for the package's own. A React package that does not list the client as a peer dependency, or lists it as an ordinary one too, is refused before anything is built.
- **A job run again publishes what is missing.** Each package already on npm at that version is left as it is.

## Tested

On Windows: `scripts/test_publish_npm_client.py`, 22 tests. They fail when the order is turned round, when the React package asks for a range, when a failed command is passed over, and when a React package that does not ask for the client is let through.

The script was also run with the real npm and `npm pack` in the place of `npm publish`, as release v0.2.7-beta.3. Both packed files were installed into a new project, and Node loaded the React package there.

## Not tested

- A real publish, and npm's provenance, which needs a release's own run.
- `npm install` of the starter by version: its `package.json` names 0.1.0. It must follow the release's version before the starter's README can say `npm install`.
