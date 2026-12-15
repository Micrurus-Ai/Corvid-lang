### A roadmap a visitor can read

**Why.** The owner said the roadmap was not professional and asked for it to be rewritten and well structured. It was 3,952 lines and 830 KB: the working record of every task since the start, with task codes, three orderings of the remaining work and old estimates. A visitor could not learn from it what Corvid will bring next.

**What this change does.** See the [proposal](../docs/proposals/a-roadmap-a-visitor-can-read.md).
- `ROADMAP.md` is one page: where Corvid is, the launch as a table, one theme and a plain list per release from 0.2 to 1.0, what is decided but not placed, what comes after 1.0, what Corvid will not do, and where the work is tracked.
- The old file is `docs/roadmap/detailed-record.md`, moved so its history follows, with a note saying what it is. Nothing was deleted, and its 132 relative links were pointed back at the repository root.
- AGENTS.md says where "the roadmap" is for each kind of work.
- Five links into sections of the old file follow it. `ROADMAP.md#releases` still works: the new page has a Releases section.
- `scripts/run_roadmap.py` reads its ordered steps from the detailed record.

**Decisions.**
- No dates and no task codes on the page. A release is a gate, and a visitor does not know what `B21` is.
- Work the launch plan leaves out is listed as "decided, and not yet placed in a release". My first draft put it under 0.3 and put generics under 1.0; neither is written anywhere, so the page would have promised something nobody decided. Generics are under "After 1.0", where the record has them.
- Each release's list is the release table's task names put in plain groups, not reworded into new promises.

**Using all three tiers.** Not a language change. The page is laid out the way the language is described: the whole application first, then what makes it safe to hand to an assistant.

**Found while doing this.** The page's launch table repeats states the launch plan holds, so the two can drift; a check that compares them is filed. This also does half of readiness item 36 (the root's 826 KB roadmap); `FEATURES.md` and the other half are untouched.

**Tested.** Every relative link on the new page and every moved link in the record points at a file that exists; the launch check's pull-request gates pass.

**Not tested.** `scripts/run_roadmap.py` was not run; it starts paid sessions. Its change is the path it reads.
