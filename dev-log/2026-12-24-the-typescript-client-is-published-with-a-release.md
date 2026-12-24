# The TypeScript client is published with a release

The owner asked on 2026-12-24 (through Desktop) for the TypeScript client to be published to npm before the launch. The package itself, `sdk/typescript/client`, is being prepared by the interop session. This entry covers the release workflow's part.

## What changed

- `release.yml` has a new `npm-client` job. It runs after a stable or beta release is published, from a version tag only, and never for a nightly, a branch or a pull request. Its permissions are `contents: read` and `id-token: write`, which npm's provenance needs. No other job sees `NPM_TOKEN`.
- `scripts/publish_npm_client.py` does the work:
  - The version is the release tag's: `v0.2.7` publishes `0.2.7` under `latest`, and `v0.2.7-beta.3` publishes `0.2.7-beta.3` under `beta`, so a beta never becomes what a plain `npm install` of the client gets.
  - Without `NPM_TOKEN`, nothing is published. A warning shows on the run's page and in its summary, and it also names anything in `package.json` that would stop the publish once the token is added. The release is not failed for it.
  - With the token, it refuses a `package.json` that names another package, is private, or does not name this repository and directory, because npm refuses provenance without that. The refusal gives the line to add.
  - A version already on npm is left alone, so running the job again is safe. It runs `npm ci` when there is a lock file and `npm run build` when there is a build script, then `npm publish --provenance --access public --tag <latest|beta>`.
- `docs/release-policy.md` says the same for a reader of the release process.

## Decisions

- **The name comes from `package.json`, and the script has no name written in.** The `@corvid` scope on npm belongs to another account (the npm user `corvid`), so the interop session has asked the owner to choose a name, such as `@corvid-lang`. A rename is then a change to `package.json` only. A test checks that the script names no package.

- **No secret means a warning, not a failure.** The owner has not yet created the npm organisation or added the secret. A failed job would turn every release red until then, and a red release run hides real failures. The site-docs job fails without its token because that token already exists. This one moves to the same rule once the secret is added; that is filed as readiness 312, so the warning cannot become permanent.
- **The version comes from the tag at publish time,** not from a committed `package.json` version. That keeps one source of the version: the tag. Otherwise the client and the release could drift.

## Tested

- `scripts/test_publish_npm_client.py`: 13 tests, all passing. They cover the version and dist-tag for each tag form, the refused tags, the `package.json` checks, the skip without a token (run against a temporary package, with nothing run and `package.json` left unchanged), and the job's `needs`, `if`, permissions, environment and setup-node registry. They run in CI's script checks.
- The existing release workflow tests (`test_release_site_docs.py`, `test_failing_nightly_issue.py`) pass.

## Not tested

- Nothing has been published, and nothing can be until the owner chooses the package's npm scope, creates it, and adds `NPM_TOKEN`. The first real publish is the proof.
- Today's `package.json` has no `repository` field, so the first run with a token would refuse and give the line to add. The interop session was told.
