# A library checks its tables at its first call

A library built with `--target=cdylib` now checks its tables at its first call, as `corvid run` and a built program check them when they start. Until each table it declares is in its database as declared, and its migrations hold every declared change, each call returns `RuntimeError` with `corvid run`'s words under the library's file name, and the agent does not run:

```text
`libbooks` did not start: table `Book` of database `library` does not exist yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

The library reads `migrations/` from the host's working directory. It asks on each call until the tables are ready, so a host that migrates while it runs calls again and that call runs, without reloading the library. See [the tables reference](../docs/reference/tables.md#what-is-checked-before-a-program-starts).
