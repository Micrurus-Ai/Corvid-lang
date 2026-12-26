# Readiness list: eighth batch of ticks and new items

Docs only: `docs/launch/market-readiness.md`. No code changed.

## Ticked

Each pull request was confirmed merged before its item was ticked. The summary of each tick is taken from its pull request.

- 91: #1370, an irreversible effect with no `trust:` line is warning W0104.
- 267: #1377, one function gives every server, the contract, OpenAPI and both clients a returned error's status.
- 497: #1381, `@status` is warned (W0703) until a server answers it.
- 333: #1375, one writer for a `Float` and one stop for the four `Float`-to-`Int` conversions.
- 467: #1386, replay warns for a served result whose secret was replaced.
- 529: #1387, filed and ticked at once, as #1387 asked: differential replay compares the live answer in its redacted form.
- 419: #1391, replay notices a prompt's changed return type.
- 479: #1365, a package's summary follows its own files.
- 517: #1388, `corvid package publish` pins a package's own files.
- 477: #1360, a schedule of an imported agent is checked.

## Interpreter half done, left open

- 495: #1385, which carried #1378's commits; #1378 was closed as included. Groups follow `==`.
- 523: #1385, a sorted stream sorts by value.

Both stay `- [ ]` under "Done means the interpreter and native code": a built program refuses stream fan-out by name, and 344 ("Stream fan-out (`split_by`, `merge`, `ordered_by`) has no native half") holds the native half. Each note says "Interpreter half done 2026-12-25 (#1385)" and "Native is open with 344".

## Filed

Desktop's odd numbers, continuing from 529, the highest odd number on `main` and in open pull requests' diffs of the list:

- 531, after 200a (#1393): an undeclared alias in an expression may still get two errors.
- 533, 535 and 537, after 521 (#1395): the interpreter's job runner skips a job whose agent does not exist and only counts it; two agents of one name in the root file and a module make a job run whichever comes first; an arity error for an agent imported under another name names the module's agent.
- 539 and 541, after 519 (#1392): a web bundle leaves out a package's files other than its entry; `corvid check` passes a call through the alias of a module that did not load.
- 543, after 529 (#1386): the board's browser check once read a confirmed request as declined (run 51860909039), cause not found.
- 545, after 419 (#1391): a changed record type is described in replay's divergence by its shape, not its name. It holds on both engines, so it is filed here; its native part is Mac's.
- 547, after 523 (#1385): a stream of records cannot be sorted by a field; the form needs a grammar proposal.

## Left alone on purpose

- 519 (#1392), 521 (#1395), 200a (#1393), 525 (#1397) and 527 (#1394): their pull requests are still open.
- The item #1379 filed as 511: the Mac session renumbers it in its own pull request.

## Tested

- Each ticked and filed number appears exactly once in the list, checked with `grep`.
- `scripts/launch_check.py --on-a-pull-request`: every gate passes.

## Not tested

- Nothing was built; no code changed.
