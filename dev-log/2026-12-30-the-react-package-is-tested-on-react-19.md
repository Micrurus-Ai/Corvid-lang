# The React package is tested on React 19

## What it is

`@corvid-lang/react` said it needs React 18 or newer, and was tested on 18.3.0 alone. It now says it works with React 18 and 19, and `scripts/verify_react_package.py` runs on both. `corvid generate frontend` writes a new starter on React 19.3.1; it wrote 18.3.0.

On each version the check runs the hooks' tests, installs the packed package in the starter, type-checks and builds it, sees that a wrong prop is refused, and renders two components in Node.

## Decisions

- **The range names what is tested: `^18.0.0 || ^19.0.0`.** `>=18` also promised every later React. The check fails when the range and the two tested versions differ.
- **A new starter is on the current React.** A project that begins today should not begin a major version behind. An app that is already written keeps the version in its own `package.json`.
- **The package is still developed on 18.** The starter covers 19, so the two pins between them cover both, and no third place names a version.
- **The package's own types are checked against each React's.** The starter sets `skipLibCheck`, which would hide a type that React 19 removed, so the check turns it off.

## Found on the way

Nothing in the package needed a change for React 19.

## Tested

On Windows, with Node 25: `verify_react_package.py` with React 18.3.0 and 19.3.1, and its refusal of the old range; the hooks' six tests, once by hand, on React 18.0.0; the tests of `corvid-abi`; the workspace check; the launch check.

## Not tested

- Linux, until the pull request's own run.
- The starter in a browser, or against a running app, on either version.
- Every release between 18.0.0 and 19.3.1.
