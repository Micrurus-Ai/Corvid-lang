# A run checks its tables before it starts

`corvid run` and `corvid act` now refuse to start when a table the program declares is not in its database as declared, in the words `corvid serve` uses:

```text
error: `corvid run` did not start: table `Book` of database `library` has no column `category` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

They stop for a missing table, a missing column, a column whose declared type changed with no migration, and a database changed by hand. Nothing of the program has run, and the refusal is the same whether the program would run as native code or on the interpreter. Before, a run started on whatever the database held: it counted the rows of a table whose column had changed type, read `None` from an optional column that was never migrated, and said a column that was not there "holds Null".

The check covers every declared table, so a program that declares a table must be migrated before it runs, even when the run never uses the table. `corvid test` needs no migration, as before.

A program built with `corvid build` makes the same check when it starts (see [the next entry](2026-12-30-a-built-program-checks-its-tables-before-it-starts.md)). See [the tables reference](../docs/reference/tables.md#what-is-checked-before-a-program-starts).
