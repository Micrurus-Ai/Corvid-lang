### Each build reads what earlier releases wrote

**Why.** The stability page promises that stored data and traces stay readable, and said the promise held only once something checked it (market readiness, item 86; proposal "upgrades without pain", slice 2). Nothing did.

**What changed.**
- `tests/compatibility/program` is one fixed program: a table with a migration, a model call answered from a recorded answer, and a clock read.
- `scripts/capture_compatibility.sh CORVID NAME` runs it with a given `corvid` and keeps what was written in `tests/compatibility/releases/NAME`: the database, the migration and its state, two traces, and the line each run printed.
- `releases_read_what_earlier_ones_wrote` makes the current build, for every release in the collection, find the database migrated with no drift, find the stored row, and replay each trace to the line that release printed.
- Releases 0.2.0 and 0.2.1 are captured from their published Linux binaries (checksums verified against each release's `SHA256SUMS.txt`). The current build reads both.
- The stability page now says what is checked and what is not, and its data promise starts at 0.2.0.

**What it found.** A trace written by 0.2.0 or 0.2.1 does not record which program it is a run of, so `corvid replay TRACE` alone is refused on the current build, by name, with the command that works (`--source`). With it, both releases' traces replay to the same output, the recorded timestamp included. The refusal is the rule working; the page tells readers about it.

**Decisions.**
- *Files the release's own binary wrote, not files written to look like them.* A fixture made by today's code proves today's code reads itself.
- *One program for every release,* spelled in syntax the oldest release accepts, so a difference between releases is a difference in Corvid.
- *The page promises only what the collection holds.* Corvid's own tables (approvals, sessions), tool-call and approval traces, random draws and built binaries are not captured yet, and the page says each joins the promise when it joins the collection.
- *Captured files are kept byte for byte* (`-text` in `.gitattributes`): a converted line ending is a different file.

**Tested.** The three tests pass against both releases. Changing one recorded line by a second makes the replay test fail and print both lines, so the comparison is real; the file was then restored.

**Not tested.** Windows and macOS binaries of the old releases (the Linux x64 ones were captured). Native runs. Anything the fixed program does not do, as listed above.

**Still to do.** The release workflow capturing each new release and opening the pull request that adds it (slice 3); widening the fixed program to approvals, sessions, tool calls and random draws, which means recapturing nothing old: older releases simply have fewer files.
