### Repository housekeeping: the old logs, `FEATURES.md`, and the benchmark results

Three cleanups the owner asked about on 2026-12-09, one commit each. No source behaviour changes; the only source line touched is a comment that named a deleted file.

**The two old single-file logs moved to `docs/archive/`.** `dev-log.md` (1.5 MB) and `learnings.md` (0.5 MB) hold the entries before 2026-12-01. Moved with `git mv`, so their history follows. The 43 links to them and the 218 relative links inside them were rewritten, and the prose that names their location (`AGENTS.md`, `CONTRIBUTING.md`, `ARCHITECTURE.md`, the README) was updated.

**`FEATURES.md` removed.** It was a feature plan by version from the Python-transpile days. It said v0.2 was in progress, named a build target that was retired, and listed work as deferred that has shipped. What is planned is on the roadmaps; `CONTRIBUTING.md`'s scope section points there and at `docs/proposals/`. Closed roadmap entries and a dated audit that mention the file by name are left as the record they are.

**The benchmark results were kept, against the first plan.** The suggestion was to delete the 78 files in `benches/results/` because `benches/.gitignore` ignores that folder. Checked before deleting: 30 of its 32 entries are cited as the evidence for published numbers, mostly by the performance guide, and `corvid bench compare` reads its default session from there. The ignore rule keeps local runs out; the committed files were added on purpose. Deleting them would have removed the proof behind published figures and broken a command. A README in the folder now says this.

**Links.** 201 relative Markdown links were broken before this change and 201 after: none added, none of the old ones fixed here. Filed.

**Found and filed on the roadmap.** The 201 broken links and a CI link check; the twelve copies of two demo binaries (424 MB per checkout); splitting `ROADMAP.md`.

**Found and fixed in my own tooling.** A scratch edit script I had named `nt.py` shadowed Python's `nt` module, so running any other scratch script from the repository re-applied its edit to `native_ability.rs`. That is where the duplicated test in #388's first commit came from. The script is deleted and scratch scripts now run isolated (`python3 -I`).
