# Messages that contradicted themselves

Readiness items 803 and 937, the last part of 861, and a wording the native session found out of date.

## Decisions

- **803: the error for two types of one name knows Corvid's own too.** `TypeOfTheSameName` told apart types that two files declare. One side may now be the built-in, and a `Result` that differs on one side is opened, as a `List` and an `Option` were. The hint says to rename: a built-in cannot be imported under another name.
- **937: the schema keeps `19.99` where the rule takes it,** so a published contract changes only where its example was wrong. Elsewhere it shows what a form's sentence shows (`amount_such_as`), or nothing when no example can be found.
- **861: the grant endpoints read a bad body's words from `SentJson`,** which every action's body goes through.
- **A tensor was refused as one "which only the interpreter holds".** Native code holds them now, so it says that it cannot be read there.

## Tested

On Linux (WSL): the checker (844), the contract and its schemas (163), the public JSON form (138), the runtime's grant tests (7), the error reference, the check of what messages say, and grants on both servers. The old message of 803 was seen on the build before.

## Not tested

An assistant that reads the new example. The old wordings of 937 and 861 were read in the code, not run.
