### No internal names in help text

**Why.** `corvid --help` and its subcommands said "Slice 33Q17b", "(B43)", "Phase 40", "(33M)" and "35V2-P43-T-LR-phase-43-ai-helpers": the roadmap's names for the work that added a command or flag. The second AI tester (2026-12-13) read them as noise (market readiness item 130). They tell a user nothing, and they make a finished tool read as a work in progress.

**What this change does.**
- Rewrites the help comments of 199 commands and subcommands so none carries such a name: 58 places in nine files under `crates/corvid-cli/src/cli/`. Where a name stood for a reason, the reason is said in plain words ("A later version adds…", "Use recorded production runs as the test suite"); where it stood for nothing, it is gone.
- `help_text_has_no_internal_names` asks every command and subcommand for its help and refuses slice codes, backlog numbers, "slice N" and "Phase N". A second test holds the matcher itself: it must flag the seven real examples and pass ordinary text such as `10MB`, `SHA-256` and "the first phase of a deploy".

**Decisions.**
- *The test runs the built command, not a list of files.* Help text comes from many files and from generated parts; what a user sees is the only thing worth holding.
- *Comments that are not help text keep their references.* A slice name in a code comment tells a maintainer where to look. This change is about what a user reads.

**Not done here.** The second half of the item: sixty commands in one flat list. Grouping them by what a person is doing is a design choice (which groups, which commands are hidden from the first page) and gets a proposal first. The item stays open for it.

**Tested.** Both new tests pass. The walking test failed on the first build with the one place my edit missed, a name split across two lines, which is the case it exists for.

**Not tested.** No other suite was run; only comments changed.
