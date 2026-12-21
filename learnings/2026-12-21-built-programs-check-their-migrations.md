# A built server refuses a table change no migration holds, as `corvid serve` does

A program built with `corvid build --target server`, or as a job runner, checks at start that its `migrations/` folder holds every SQLite table change the program declares. If one is missing, it refuses to start with the same sentence `corvid serve` and `corvid jobs run` give, under its own name:

```text
$ corvid build main.cor --target=server && ./target/server/main_server
`main_server` did not start: the program declares changes no migration holds yet: database `desk`: table `Note`: …; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

What to know:

- **The migrations are read when the program starts, not when it is built.** Write the migration with `corvid migrate plan`, apply it with `corvid migrate up`, and start the same binary again. No rebuild is needed.
- **It reads `migrations/` in the folder it is started in,** as `corvid serve` does. Start a built server from its project folder, or copy `migrations/` beside it.
- **The table declarations are the ones the program was built with.** Changing `main.cor` after the build changes nothing until you build again.
- **SQLite only for now.** On Postgres, neither `corvid serve` nor a built server checks the migrations yet.
