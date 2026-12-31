# A record can have any name in the TypeScript client

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A generated TypeScript client compiles whatever your records are called.** A public record named `Page`, `Api`, `Promise`, `Array` or `Record`, or as another type the client uses, gave files that did not compile. You import the record from `types.ts` under its own name. One named with a word TypeScript keeps for itself, such as `string` or `class`, is exported with an underscore: `string_`.

**A record with a `Page<T>` field compiles too.** `types.ts` used `Page` without importing it.

Code that uses a client which compiled before needs no change.
