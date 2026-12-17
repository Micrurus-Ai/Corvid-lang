# The reference pages name no internal task

2026-12-17

Some messages and reference pages still named the project's own pieces of work, such as "slice 41M", "Phase 36" or "(retired declarations RD-1)". These names tell a reader nothing. They now say what is true today:

- `corvid connectors run --mode real` for a connector with no live client used to say "is not yet wired (slice 41M pending for ms365/calendar/files)". It now says that real mode runs against a live service only for `tasks`, `gmail` and `slack`, and to use `--mode mock` or `--mode replay` for any other connector.
- A qualified name such as `lib.Card`, checked without its imports, used to say cross-file resolution "is not yet implemented (lang-cor-imports-basic-resolve)". That was no longer true. It now says the source was checked without its imports, and to check it as a file, such as `corvid check app.cor`.
- The error reference (`docs/reference/errors.md`) no longer names a task in what seventeen codes mean (E0115, E0119, E0256, E0259 to E0264, E0283, E0303, E0404, E0723, E0730, E0731, E0733 and W0210).
- The core semantics page (`docs/reference/core-semantics.md`), which `corvid contract list` and `corvid claim --explain` also print, no longer names a phase, slice or task in any guarantee. Where a row said work was "filed as" a task, it now says what is not built yet.
- The CLI reference's headings no longer carry phase numbers ("Jobs", not "Jobs (Phase 38)").
- A generated Dockerfile's comment no longer says "See slice 33Q5".

A test reads every message in the source, and now also these three reference pages, and fails on any phase, slice or task code it finds.
