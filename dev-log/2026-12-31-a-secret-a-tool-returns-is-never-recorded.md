# A secret a tool returns is never recorded

## What it is

A program's own tool, or an imported Python function, can be declared to return a `Secret`, alone or inside another type. No JSON makes a `Secret`, so a reply that holds one fails the call. The trace of that failed call held the reply as it came, with the secret in plain text on disk. This is item 1011.

## Where it was

The runtime records a tool's reply in one place, `dispatch_tool`, and did not know the tool's declared type. The interpreter found that the reply did not fit only after it was recorded. The same place feeds a durable job's journal and the record of a request held for approval.

## Decisions

- **The reply is read by its declared type before anything records it,** when that type can hold a `Secret` (`holds_secret`). The runtime takes the reader from the interpreter, so there is still one decoder.
- **What was decoded is recorded, not what was sent.** The decoder passes over a field the type does not name, so `{"name": "ana", "pasword": "…"}` fits an `Account` whose `password` is optional. Desktop pointed this out. Leaving every such reply out of the trace was simpler, but `None`, `[]` and an `Err` work today and would no longer replay.
- **A reply that does not fit is recorded as the failure alone.** A replay reaches the same failure from it.
- **The failure quotes nothing that was sent.** It says what was expected and where. A decoder's error can quote the reply: a choice's name (`expected one of Closed, Open, found "…"`), the number a rule refused, or a map's key in the path. A test found this one. The place is shown up to the first name the program did not declare. The first version left the place out only for a type with a map in it; the automated review found that `Uncertain<Secret>` in a record's field refuses a key it does not know and puts it in the place too.
- **A type that cannot hold a `Secret` is recorded as before,** fit or not. A developer needs to see what the tool sent.

## What else changes

- For such a tool, a reply that does not fit now counts as a failure for its `breaker`. It counted as a success.

## Tested

On Windows:

- Five new tests of the interpreter's side. The two that look for the secret in the trace fail on the code before.
- Two new tests with real Python: `corvid run` with a replay of its trace, and `corvid serve`. No secret is in any file they leave.
- The interpreter's tests: 368 pass. The runtime's: 1,460 pass. The 21 test files of the command that import Python, use a `breaker` or name a `Secret`: 69 pass.
- The workspace check, the corpus and the launch check.

## Not tested

- `cdylib_catalog`, `gc_verify`, `typeinfo_tracer`, `cycle_collector` and `weak`, five of the runtime's test files, until the pull request's own run. The first has a test that fails on Windows on `main`, which #1719 fixes.
- The command's other test files, and Linux, until the pull request's own run.
- A tool that puts a secret in the message of its own error. That text is recorded as the tool wrote it, as before.

## Found and not fixed here

- `corvid check` accepts a declaration whose every useful answer fails. That comes next: an error where no answer can work, a warning where some can.
