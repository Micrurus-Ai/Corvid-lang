# A library checks its tables at its first call

Readiness item 772. `corvid run`, `corvid act`, a program built with `corvid build`, a built server and a job runner refuse to start until each declared table is in its database as declared (689). A library built with `--target=cdylib` or `--target=staticlib` makes no such check. Each call that reaches a missing table or an absent column returns `RuntimeError` with the migrate commands, and a column whose type changed with no migration is read as stored. A host learns the library cannot run only from the call that fails, and may already have acted on earlier calls that did not touch a table.

## The design

A library has no start of its own: its runtime starts at its first call (`corvid_runtime_embed_init_default`). That start already refuses a configuration that does not read: the agent does not run, the call returns its zero value, and the host reads why with `corvid_last_failure`. A later call starts the runtime once the host has fixed the configuration.

The table check joins that start, with the same shape:

- The build writes the library's tables and what its migrations must hold into `corvid_library_declare`, as it writes them into a built program's `main` (`StartTables`). A new runtime call, `corvid_library_start_tables(json)`, keeps them.
- At each call, once the runtime is up, the library asks `ffi_bridge::start_tables::refusal`, the same function a built program, a built server and a job runner ask, until the answer is that every table is ready. From then on it does not ask again.
- A refusal is the call's failure: `RuntimeError`, the refusal's words, and the agent not run. The host migrates and calls again, and that call runs.
- The refusal names the library as its file is named, without a directory or an extension, as a built program's refusal names the program.

```text
`libbooks` did not start: table `Book` of database `library` does not exist yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

`migrations/` is read from the host's working directory, as a built program reads it from its own.

## Alternatives

- **Ask once, when the library is loaded.** A library has no load hook that runs on every platform and for a static link, and a refusal at load has nowhere to go but the process's exit. The first call can hand the refusal to the host as a typed failure.
- **Ask on every call.** The check opens each database, which costs a round trip per call for no new answer once the tables are ready. Asking until ready gives a host that migrates while running the same result.
- **Remember a refusal.** A host that migrates while the library is loaded would have to reload it. Asking again until ready lets the next call run.

## Three tiers

The check is backend-only. A host (an interface, a service, an agent's tool) learns that the library cannot run from a typed failure in words it can show, before any of the library's work happens. Nothing is exposed to an AI.

## Both engines

A library has no interpreter of its own; the same program under `corvid run` refuses in the same words. The test runs the program under `corvid run` and loads the built library in a host, and compares the words.

## Stability

This is the change of meaning the owner approved on 30 December with #1558 ("a program won't start until its tables are migrated"), carried to libraries. A library call that ran on an unmigrated database before now returns `RuntimeError` with the refusal. It has its own heading in the release record.

## Out of scope

Sharing the check's connections with the calls that follow.
