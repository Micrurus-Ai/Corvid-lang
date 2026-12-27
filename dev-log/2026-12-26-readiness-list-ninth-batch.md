# Readiness list: ninth batch of ticks and new items

Docs only: `docs/launch/market-readiness.md` and one sentence in `docs/releases/next-a-served-contract-says-when-it-was-made.md`. No code changed.

## Ticked

Each pull request was confirmed merged before its item was ticked. The summary of each tick is taken from its pull request.

- 200a: #1393, a type written with an alias the file never imports is one error, `E0304`.
- 519: #1392, every file of a package is cached by its digest, so a package of several files builds offline. Also fixed there and said in the tick: a package file that imports another of its own files could not be compiled into a program.
- 521: #1395, every reader of a schedule's target reads the agent the resolver bound; an unknown target is `E0301` and a target that is not an agent is `E0284`.
- 527: #1394, `E0272` counts only the arms that can hand a name on; new `E0274`; native code hands a failed guard's bindings on.
- 533: #1407, a job whose agent is gone is dead-lettered on its first attempt and says why.
- 531: #1408. The tick says the premise was wrong: there was one error already, but the wrong one.
- 354: #1400, with #1396 for a built server. 354 was already on `main`.

## Updated, left open

- 89: stale for Python. A generated Python client has a method per action (`generated_python_client.rs::every_generated_call_reaches_its_server`); open for Swift and Kotlin.
- 90: the launch check now counts and prints the error codes that can show a fix (#1406). Publishing the number to readers and raising it stay open.
- 525: #1397 covers an argument that calls an agent or a calc; the note lists what remains.
- 335: the interop audit (#1410) found the unknown-target error also leaves out `jobs`; #1415, not merged, fixes the error's half. The book's half stays, at its new lines.

## Filed

549 and 551 were reserved for the Mac session's items. New items continue from 553, odd only. No odd number from 549 up was in use on `main` or in any open pull request's diff of the list.

- **549** (Mac's), after 358: a parity test can pass a program `corvid build` refuses.
- **551** (Mac's), after 320: a built program reports a refused tool call on one line with no source place (#1417 holds an ignored test).
- **553**, after 527: a name given a value on only some paths can be read where it has none (#1404, open, refuses it with `E0275`).
- **565, 567, 569, 571**, after 553, from #1404: no native guard for reading an unwritten local; only a literal `while true` counts as always running; an arm ending in `?` counts as reaching the end; `E0275` gives no line for "the `if` above".
- **555, 557, 559, 561**, from #1394: a pattern binding a name from before the `match` again reads differently after it on each engine; a name every arm binds cannot be read after the `match` in a built program; two native refusals #1394 added, each with its widening.
- **563**, after 549, from #1394: parity tests cannot link in a shared build directory.
- **573, 575**, after 433, from #1405: an old job's retry is found by rebuilding its text; an empty refused reply becomes an Anthropic turn with no content.
- **577, 579, 581**, after 533, from #1407: `skipped=` has no removal date (not before 2027-06-26, by `docs/stability.md`); `jobs explain` and the loop summaries print older reasons unscrubbed; the reason's commands leave out `--state`.
- **583, 585**, after 531, from #1408: the capitalisation rule can give import advice for a misspelled local; `approve other.Thing(...)` is still `E0301`.
- **587, 589**, after 377, from #1403: `mcp_call` under another name may be missed; `E0290` prints an absolute path.
- **591**, after 541, from #1411: each module's imports are loaded twice.
- **593, 595, 597**, after 335, from #1410's audit: three of its four findings (the fourth is in 335). #1415, which fixes them, is not merged, so they are filed open.
- **599, 601**, after 597, from #1415: `std:path` could run natively; a program's own tool named like a standard tool is taken for it.
- **603, 605, 607**, after 506, from #1413: `corvid test` and `corvid jobs run` skip the Python start check; the install hint names the module, not the package; the replay-without-Python test runs only with NumPy.
- **609**, after 551, from #1417: native HTTPS, redirects, a `POST` body to a URL known at run time, and timeouts are untested.
- **611**, after 340, from #1409: a run record counts a returned error as a failure.
- **613**, after 90: each new error code made another pull request's error page stale. Filed and ticked at once, since #1406 fixed it.

## Left alone

- 377 (#1403) and 541 (#1411): their pull requests are still open.
- 495 and 523: Mac's #1416, which opens `corvid build` to stream fan-out, is still open.
- 433: Mac's #1414 ticks it.
- Mac's even items (346, 350, 352, 356, 358, 360, 362) and the item #1379 filed as 511.

## Tested

- Each ticked, updated and filed number appears exactly once in the list, and no number appears twice, checked with grep.
- `scripts/launch_check.py --on-a-pull-request`: every gate passes.

## Not tested

- Nothing was built, because no code changed. The findings filed from open pull requests are as those pull requests describe them; they were not reproduced here.
