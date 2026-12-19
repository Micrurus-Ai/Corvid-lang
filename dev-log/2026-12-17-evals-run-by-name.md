# Evals run by name

2026-12-17. Market readiness item 194, filed with 179.

## What was done

`corvid test --only <text>` ran the tests whose names hold the text and left every eval out, because an eval's baseline describes all of the file's evals. Now evals are chosen the same way:

- the evals whose names hold the text run;
- their baseline is compared for them alone, so a chosen eval that scores lower than its baseline fails the run, and an eval that was not chosen is not counted as removed (a chosen one that is gone still is);
- the report says "ran 1 of 2 evals: those with `doubling` in their name, against the baseline for those alone";
- a text that names no test and no eval lists both;
- `--update-baseline` with `--only` stays refused: a baseline written from some evals would drop the others' scores. The command line refuses the pair, and the runner refuses it too for a caller of the driver.

The testing chapter says so.

## Tested

- `test_only_some_by_name::only_runs_the_evals_it_names_against_their_baseline` (new). It checks:
  - one eval of two runs;
  - the other is not reported as removed;
  - a lowered score in the chosen one fails the run;
  - the pair of flags is refused.

  The old test, which held that evals were left out, is replaced by it.
- The rest of `test_only_some_by_name` (4) and the driver's `test_runner` tests (6) passed.
- Not tested: an eval whose name is gone from the file but kept in the baseline, chosen by a text that matches it. The rule counts it as removed; no test holds it.
