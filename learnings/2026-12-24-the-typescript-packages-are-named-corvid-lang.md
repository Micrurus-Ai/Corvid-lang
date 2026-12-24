# `@corvid/client` is now `@corvid-lang/client`

The two TypeScript packages have new names, because `@corvid` on npm belongs to someone else: `@corvid-lang/client` and `@corvid-lang/react`.

If your project uses a generated TypeScript client:

1. Write the client again: `corvid contract ts-client`. It imports the new name.
2. Change the name wherever you wrote it yourself: your imports, `paths` in `tsconfig.json`, and `package.json`.
3. Install the package again from its folder.

`@corvid/ui` is a Corvid package and not an npm one. Its name stays.
