# A starter asks for the packages of its own Corvid

## What it is

`corvid generate frontend` wrote version 0.1.0 of `@corvid-lang/client` and `@corvid-lang/react` into a new starter. A release publishes both at its own version, so npm would never have had the version the starter asks for. The starter now names the version of the `corvid` that wrote it.

This is the first part of readiness item 1002.

## Decisions

- **The version is the compiler's own.** The release workflow refuses a tag that differs from it, and publishes both packages at that tag's version. So the two cannot differ, and no release has a number to update by hand.
- **The starter's README still installs from a copy of the repository.** Neither package is on npm. It will say `npm install` in the release that first publishes them, and not before. That is the part of item 1002 still open.

## Tested

On Windows: the starter's own test, which failed before the change; the tests of `corvid-abi`; `verify_react_package.py`, which installs the two packed files in the starter in place of the versions it names; the workspace check; the launch check.

## Not tested

- `npm install` in a starter from npm itself, which needs the packages published.
- Linux, until the pull request's own run.
