# Adding full-ci runs the full suite now

Readiness 770, found by the interop session on #1617. #1624 made a run read a pull request's labels when it decides, not from the event that started it. Two weaknesses remained:

- **A label added after a run decided was still missed** until the next push.
- **A test leg that ran nothing read as a pass.** In a short check, three of the four workspace test legs pass in seconds, which looks like a full green run to whoever merges.

## What changed

- **`.github/workflows/full-ci-label.yml` (new):** runs when a label is added to a pull request, and ends at once unless that label is `full-ci`. For each workflow that calls `changed-code.yml`, read from the repository so a new caller needs no change, it takes the run for the pull request's newest commit:
  - it waits for that run's decision, then reads the decision's `labels now:` line;
  - a run that saw `full-ci` is left alone, so `gh pr create --label full-ci` costs nothing;
  - a run that decided without it is stopped and run again, and the new run reads the label.

  A fork's pull request cannot be re-run from its own event, and the workflow says so.
- **`ci.yml`:** a workspace test leg skipped by the short check raises a warning annotation and writes a line to the run's summary, naming the leg and saying to add `full-ci`. The job keeps its name, because the required checks match on it.
- **`changed-code.yml`:** the header says how a label is read now.

## Decisions

- **A workflow of its own, not `labeled` on each caller.** The callers cancel an older run of the same pull request when a new one starts. A `labeled` trigger there would cancel the running suite whenever any label was added. Each job would also need a condition to skip for other labels.
- **Re-run, not a new run.** A re-run keeps the commit and its place under the pull request's checks. Because the decision reads labels when it runs, the re-run sees the label.

## Tested, and not

- The YAML of both files parses.
- `actionlint` and `shellcheck` are not installed on this machine, so neither checked the scripts.
- A workflow triggered by a label runs from the default branch's copy, so `full-ci-label.yml` cannot run before it is on `main`. Its first test is the first pull request labelled `full-ci` after it lands; I will label one and watch.
- The warning on a skipped leg shows on this pull request's own run only if that run takes the short check. This pull request changes a workflow, so it runs in full.
