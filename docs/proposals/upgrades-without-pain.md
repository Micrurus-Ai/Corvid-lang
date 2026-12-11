# Upgrades without pain

Decided by the owner on 2026-12-11, with the [stability page](../stability.md): solve what hurts developers when a language or a model moves under them. Three things are not solved today. This proposal covers all three and builds them in order.

| Pain | Today | After |
| --- | --- | --- |
| You do not know what an upgrade will break until you try it | Two commands that each know part of it | `corvid upgrade check` lists every line, `corvid upgrade apply` fixes what can be fixed |
| Nothing proves a release reads what earlier releases wrote | A promise on a page | A collection each release adds to, read by every later release in CI |
| A new model quietly changes your answers | Replay, trace comparison and evaluations, separately | One report: which answers changed, and which evaluations moved |

## What exists, read before designing

- `corvid upgrade check PATH` reports a fixed list of text substitutions (an old export spelling, three schema version strings, schedules with no policy) and `corvid upgrade apply` makes them. It does not compile the project, so it knows nothing of the compiler's own deprecation warnings.
- `corvid fmt` rewrites the two spellings the compiler deprecates (`fn` to `calc`, `fn (x) -> e` to `x -> e`) and proves the rewrite leaves the program unchanged.
- The compiler warns on those two (`W0211`, `W0212`) and on a retired call (`W0210`).

So a project with `fn` in it gets a clean report from `corvid upgrade check`, and the release that turns `fn` into an error breaks it. Two tools each hold half of "what must change before the next release", and neither says so.

## 1. The upgrade preview

**The rule that makes a preview possible.** The stability page says anything that will stop compiling is a warning first, for two releases and six months. So the release you are on already knows everything the next one may refuse. A preview is not a guess about the future; it is the list of deprecation warnings in your project today.

**The design.** `corvid upgrade check` becomes the one command:

```console
$ corvid upgrade check .
corvid upgrade report
finding_count: 2
src/main.cor:12 [deprecation] W0211 occurrences=1 replacement=corvid upgrade apply
  `fn` is now `calc`: write `calc total`
src/main.cor:30 [deprecation] W0212 occurrences=1 replacement=corvid upgrade apply
  a lambda is written without `fn` now: `x -> ...` or `(a, b) -> ...`
```

- It compiles each source file and reports every warning the compiler marks as a deprecation, with file and line, beside the substitutions it reports today.
- Each finding says whether `corvid upgrade apply` fixes it (`replacement=`) or it is changed by hand (`manual review`).
- It exits non-zero when anything is listed, so CI can hold a project to "ready for the next release".
- `corvid upgrade apply` also makes the rewrite `corvid fmt` makes, by calling the same function. One rewriter; two commands that reach it.

**What marks a warning as a deprecation.** One list of codes beside the warning kinds, `STOPS_COMPILING` (`W0211`, `W0212`), and `stops_compiling()` on a warning. A new deprecation adds its code there. A call to something the program itself marked `@retired` (`W0210`) is not on it: that is the program's own interface, not something a Corvid release will refuse.

**A file with errors** cannot be listed in full. It is reported as not checked, and fails the check, never passed over.

**As built, the report keeps the format `upgrade check` already had** (shown above), with the line added. A summary line counting what `apply` fixes is left for a later change, with the rest of the report's wording.

**Alternatives considered.**
- *A new command, `corvid upgrade preview`.* A second command beside `check` for the same question; the simplicity rule says one obvious way. `check` already promises "report migrations without modifying files".
- *Ask the next release.* Download the next version and compile with it. That needs a network and a release that exists; the warning rule makes it unnecessary.
- *Leave it to `corvid check`'s warnings.* They are shown, but mixed with every other warning, with no count, no exit code, and no word on what fixes them.

**Three tiers.** The backend knows which lines will stop compiling; the same list covers routes, views and prompts because they are one program. An assistant reads the JSON form (`--json`, which exists) and can apply the fixes. The interface gains nothing from this slice.

## 2. Proof that old data and traces stay readable

**The design.** A directory, `tests/compatibility/<release>/`, holding what that release wrote for one fixed program: a SQLite database with the tables Corvid keeps (approvals, sessions, migration history, a user table) and a set of traces (a model call, a tool call, an approval, clock and random reads). One test opens every database and replays every trace with the current build.

- The release workflow writes the directory for the release it publishes and opens a pull request adding it. Nothing is added by hand.
- A release that cannot read an older directory fails CI, on the pull request that broke it.
- A trace that is refused must be refused by name; the test accepts a refusal only for a release listed, with its reason, in a file beside the collection.

**Releases already out.** 0.2.0 and 0.2.1 predate this. Their directories are captured by running the published binaries; if the current build reads them they join, and the stability page's promise moves back to cover them. If it does not, that is a finding to fix or to state.

**Alternatives considered.** *Version numbers in each format and a table of what reads what:* says what should work, proves nothing. *Only the latest release's files:* the promise is "every earlier release".

## 3. What a new model changed

**The design.** One command over recorded runs:

```console
$ corvid replay --model claude-haiku-5-5 traces/
ticket-17   triage      Urgent -> Normal        changed
ticket-18   triage      Low                     same
summary-3   summarize   (text differs, 81% similar)   changed

2 of 3 answers changed. Evaluations: triage_quality 0.94 -> 0.88.
```

It re-asks each recorded model call of the new model, with every tool call, clock read and random draw taken from the recording, and reports the answers that differ and the evaluations that moved. The pieces exist (differential replay against a model, trace comparison, evaluation baselines); what is missing is the one report. This slice begins by reading those three and may find the command is mostly there, as the first slice did.

**Cost.** Re-asking calls a model and costs money. The command says how many calls it will make and their priced bound before it makes one, and needs `--yes` or a budget, per the rule on consequential defaults.

## Slices

1. `stops_compiling()` on warnings, `corvid upgrade check` reporting them by line with what fixes each, and `corvid upgrade apply` calling the formatter's rewriter.
2. The compatibility collection for the current build, and the test that reads it.
3. The release workflow adding each release's directory; capture of 0.2.0 and 0.2.1.
4. The model-change report.

## Not in this proposal

Upgrading the `corvid` binary itself (the installer does that). Rewrites that change what a program does: a change of meaning is announced and approved as the stability page says, never applied by a tool.
