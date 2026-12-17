# The reference pages name no internal task

2026-12-17. Market readiness item 99.

## What was done

Earlier work (#642, #672) took task names out of messages and added a check that reads every string in the crates' source. That check missed three kinds of place a user reads:

- **A string's second line.** It read a line at a time, so a message whose task name sat on its continuation line passed: `corvid connectors run --mode real` said "not yet wired (slice 41M pending for ms365/calendar/files)". The check now reads each string literal whole, across lines, skipping comments, character literals and raw strings correctly.
- **Capitalised and lettered names.** It looked for `Phase 21` and `slice 9`, not `Slice 50i`, `Slice 38K`, `phase 35-E` or `slice C-2`. It now reads both words in any case, followed by a number or a lettered part.
- **Pages written from source.** The error reference comes from the diagnostics' doc comments, which the check skips as comments, and the core semantics page comes from the guarantee registry, which the check left out as "not a message". Both reach users: the registry's text is printed by `corvid contract list` and `corvid claim --explain`. The check now reads `docs/reference/errors.md`, `core-semantics.md` and `cli.md` line by line with the same rule, and the registry is no longer left out.

What it found, now rewritten in plain words that say what is true today:

- the connector refusal above, which now names the three connectors with a live client and says to use `--mode mock` or `--mode replay`;
- E0303's message and meaning, which said cross-file resolution "is not yet implemented (lang-cor-imports-basic-resolve)"; imports are resolved today, and the error fires only when source is checked without its imports, so it now says to check it as a file;
- seventeen error meanings with `Slice 50i`, `(RD-1)`, `(DR-1)`, `(lineage L3)` and the like;
- twenty-seven guarantee rows naming phases, slices and filings such as `35V2-P39-I-post-v1.0-auth-syntax-sugar`; where a row said work was "filed", it now says it is not built yet or planned for after v1.0;
- five CLI reference headings, a generated Dockerfile's comment and a SQL comment in the queue's schema;
- a debug assertion naming `Phase 35-A`.

`corvid-driver`'s own meaning check, a weaker copy of the same rule, is removed; the reference it checked is read by the one check (single source of truth).

## Decided

- **The tours' `roadmap` field stays, unshown.** Neither `corvid tour` nor the playground shows it (`render_topic_card`, `ExampleMeta`), so it is not a message. Its content is mirrored by hand as "Roadmap: [Phase 20b](../../ROADMAP.md)" lines in `docs/reference/invention-catalog.md`; see below.

## Found, not fixed here

Hand-written reference pages still carry task names: `invention-catalog.md` (its "Roadmap:" lines, which link to a `ROADMAP.md` that names no phases), `inventions.md` ("shipped (slice 46g)", "Shipped (33S1)"), `grammar.md`, `stdlib/time.md`, `stdlib/db.md` and others. These are documentation rather than messages and are many; they belong on the readiness list as their own item, with `PAGES` in the check widened as each page is cleaned.

## Tested

See the pull request for the commands. The widened check was run against the code before this change and failed on it.
