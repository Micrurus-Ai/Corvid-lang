### A migration names its source by its place in the project

**Why.** `corvid migrate plan`, run in a project with no file named, wrote the source's full path into the first line of the migration: `from /home/<person>/.../src/main.cor` (readiness item 171). The file is committed, so a person's home directory and user name went with it.

**What changed.** The line names the source by its place under the directory the command ran in, with `/` between parts: `from src/main.cor`. A source somewhere else is named by its file name alone. Nothing else in the file changes.

**Tested.** `migrate_in_a_project` and `migrate` (15 tests) on Linux. The new check, that the first line reads `from src/main.cor.` and does not hold the project's location, failed before the fix.

**Not tested.** Windows paths; the parts are joined with `/` by construction, and CI runs the same test on Windows.

**Both tiers.** A tool's output; it has no native half.
