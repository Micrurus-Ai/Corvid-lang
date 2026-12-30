# A library checks its tables at its first call

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself. It carries [a built program checks its tables before it starts](next-a-built-program-checks-its-tables-before-it-starts.md) to libraries: the same change of meaning, that a program does not run until its tables are migrated, which the owner approved on 30 December.

## A library refuses its calls on a database that is not as declared

A library built with `--target=cdylib` or `--target=staticlib` now asks about its tables at its first call, since a library has no start of its own. Each table the library declares must be in its database, with each declared column, stored as declared. On SQLite, the files in `migrations/` in the host's working directory must hold every declared change. Until they do, each call is refused before its agent runs, including a call whose agent never touches a table:

```text
`libbooks` did not start: table `Book` of database `library` does not exist yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

The call returns `RuntimeError`, and the host reads these words as it reads any failure. They are `corvid run`'s, under the name of the library's file. Each call asks again until the tables are ready, so a host that migrates while the library is loaded calls again and that call runs. Once the tables are ready the library does not ask again. A library that declares no table asks nothing.

Before, a library ran each call on whatever the database held. A call that reached a missing table or an absent column failed with the migrate commands, a column whose type had changed with no migration was read as stored, and calls that touched no table ran.

### Who is affected

A host that calls a library against a database its migrations did not bring to the library's declarations, or from a working directory without the library's `migrations/` folder.

### What to do

Run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`, and start the host from the project's folder, where `migrations/` is.
