# A built program keeps the settings it was built with

Readiness 778. A built program reads its prices, models and other settings from the `corvid.toml` the build places beside it. Building a second program into the same folder wrote that second program's `corvid.toml` over the first one's, so the first program then counted its `@budget` at the second program's prices: a `$1` budget the program was checked against could pass a call that costs `$150`. Nothing said so.

## What changed

- The build reads the project's `corvid.toml` once, records a fingerprint (SHA-256) of exactly the bytes it read inside the built program, and writes the same bytes beside it. Before, it read the file to check the program and copied it again later, so the copy could differ from what was checked.
- At start, a built program compares the `corvid.toml` beside it with the fingerprint it carries. If they differ, it refuses to start and says the file changed after the build. A program built with no `corvid.toml` refuses one that has since appeared beside it, and a program built with one refuses to start without it, and says the file is missing.
- A file named with `CORVID_CONFIG` is the operator's choice. It is used as it is and not compared, and the refusal says that this is the way to run the program with other settings.
- The same check runs for the plain program, the built server and the runners it starts, and the job runner, since all of them start through the same runtime.
- The local model catalog, which read only the file beside the program, now honours `CORVID_CONFIG` like every other setting.
- Libraries and `corvid run`'s in-process builds carry no fingerprint and are not checked: a library's settings belong to the program that loads it.
- The book's chapters on prompts and building say how a built program finds its settings.

## Choices

Checking a fingerprint, rather than giving each build a folder of its own, fixes the wrong answer now without moving any file a deployment already depends on. The proposal [each build keeps its own files](../docs/proposals/each-build-keeps-its-own-files.md) is the larger change, where two builds stop sharing a folder at all. Refusing, rather than warning, follows the rule that a consequential setting is never silently replaced: a budget counted at the wrong prices is a wrong answer.

## Tested

On macOS:
- A new CLI test builds a program at `$150` a call, then builds a server from a copy of the project at `$1` a call into the same folder.
  - The first program now refuses with the sentence above.
  - Named with `CORVID_CONFIG`, it runs and stops at its budget.
  - The server answers.
  - With the check turned off, the test fails because the program ran at the other build's prices.
- Four unit tests cover the refusal: a matching file, a changed file, a missing file and a file that appeared.
- The driver's model backends tests pass, one of them now naming its operator file with `CORVID_CONFIG`.
- These pass: runtime, driver and native code generation library tests, the workspace check with all its targets, and the whole CLI test suite (360 test binaries).

## Not tested

Windows and Linux.

## After review

- The owner approved the change on 2026-12-30 knowing its cost, relayed by the session that owns the interpreter and recorded on the pull request.
- The refusal now names the other cause a person meets: another build of the project may have put its own `corvid.toml` there. A test holds that order: a server built, the settings changed, the program built, and the server refuses with that sentence.
- A test of where every command records traces built a native job runner after the built server, which replaced the file; the server then refused, as designed. The job runner now runs last in that test.
