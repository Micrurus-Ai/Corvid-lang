# The TypeScript client is an installable package

Item 507. The owner decided on 2026-12-24 that the client is published to npm before the launch. This makes the package ready. It publishes nothing: the release does that, on the owner's word.

## What it is

`sdk/typescript/client` packs as built JavaScript with its types, the license and a README with a quick start: 27 files, 15 KB. It packed its TypeScript source before, which Node cannot run from `node_modules`.

`scripts/verify_client_package.py` packs it, checks the list of files, installs the packed file into a new project, type-checks a generated client against it with the package's own types included, sees that a wrong field is refused, and runs it in Node. CI runs it in the watchlist's job.

## Decisions

- **The committed version stays.** The release sets it from its tag.
- **TypeScript 5.9.3 builds it**, the version that builds the copies of this code that `corvid` serves.
- **No `prepare` script.** npm runs one when a folder is installed, without the compiler it needs. The starter that `corvid generate frontend` writes says to build first.
- **The check names the package once**, from `package.json`, and compares it with the name the generator writes. The name may change: the `@corvid` scope on npm is held by an account named `corvid`.

## Tested

- `verify_client_package.py` on Windows, with Node 25.

## Not tested

- A publish. `@corvid/react`, which still packs its source.
- Linux, until this change's own CI run.
