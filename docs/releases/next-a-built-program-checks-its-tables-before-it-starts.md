# A built program checks its tables before it starts

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself. It is the other half of [a run checks its tables before it starts](next-a-run-checks-its-tables-before-it-starts.md), and the same change of meaning: a program does not start until its tables are migrated. The owner approved this meaning on 30 December.

## A program built with `corvid build` refuses to start on a database that is not as declared

Before its entry agent runs, a program built with `corvid build` now checks its tables, as `corvid run` does. Each table the program declares must be in its database, with each declared column, stored as declared. On SQLite, the files in `migrations/` beside it must hold every declared change. A built program that started yesterday on such a database now refuses:

```text
`main` did not start: table `Book` of database `library` has no column `category` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

The words are `corvid run`'s, under the name the program was started as. It exits 1, as `corvid run` does for this refusal, and nothing of the program has run. It reads `migrations/` at each start, so the same binary runs once its tables are migrated. A built program that declares no table asks nothing.

Before, a built program started on whatever the database held. It ran on a table whose column had changed type, and it started a program whose run never touched its table with no migration at all.

### Who is affected

A built program started against a database that its migrations did not bring to its declarations, including a program that declares a table its run never uses.

### What to do

Run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`, beside the program.

## Not yet

A library built with `--target=cdylib` makes no check when it is loaded. A call that reaches a missing table returns `RuntimeError` to its host, with the same words and the migrate commands.
