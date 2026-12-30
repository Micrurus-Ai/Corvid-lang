# A built program checks its tables before it starts

A program built with `corvid build` now checks its tables when it starts, as `corvid run` does. Before its entry agent runs, it asks whether each table it declares is in its database as declared. It refuses in the same words, under the name it was started as:

```text
`main` did not start: table `Book` of database `library` has no column `category` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

It exits 1, and nothing of the program has run. It reads `migrations/` beside it at each start, so a migration applied after the build counts, and the same binary runs once its tables are migrated. A program that declares no table asks nothing.

Not yet: a library built with `--target=cdylib` makes no check when it is loaded. A call that reaches a missing table returns `RuntimeError` to its host, with the same words and the migrate commands. See [the tables reference](../docs/reference/tables.md#what-is-checked-before-a-program-starts).
