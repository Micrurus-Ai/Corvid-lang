# The TypeScript packages are named `@corvid-lang`

The owner chose the name on 2026-12-24. `@corvid/client` is now `@corvid-lang/client`, and `@corvid/react` is `@corvid-lang/react`.

## Why

On npm an account owns the scope of its own name. An account named `corvid` holds `@corvid`, so nothing of ours could be published there. Nothing was ever published under either name.

## Decisions

- **`@corvid/ui` keeps its name.** It is a package of Corvid's own catalog (`corvid://`), which npm has no say in.
- **Records keep the old name**: earlier dev-log entries, the archive and the detailed record.
- **One test ties the names together.** `generated_typescript_names_the_published_packages` reads each name from its `package.json`, and compares it with every file that `corvid contract ts-client`, `corvid generate sdk` and `corvid generate frontend` write, and with the React package's own source.

## Tested

- That test, and the same test with a changed name in `package.json`, which fails.
- `verify_client_package.py`, the tests of `corvid-abi`, and the tests that generate a TypeScript client.

## Not tested

- A publish. The `corvid-lang` organization on npm has to exist first, and only the owner can create it.
