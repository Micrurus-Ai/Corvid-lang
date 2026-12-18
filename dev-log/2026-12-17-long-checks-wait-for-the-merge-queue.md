# The long checks wait for the merge queue

**What changed.** A pull request now runs only its quick checks on each push. The long ones run when it enters the merge queue, on main, and (for the bit-identical rebuild and the release archive) nightly. The long ones are local models, ONNX Runtime, llama.cpp, tables on PostgreSQL, the Windows record/replay guard, platform parity, the reference demo pack, the bundle demo gate, deploy manifests and the bit-identical rebuild. The release archive check no longer runs on pull requests at all. Every action that warned about Node.js 20 moved to its current major on Node 24, outside the release workflows.

**Why.** Once the organization moved to GitHub's Team plan, about 50 jobs ran at once, and a pull request's own wait became the long jobs. Each push to a pull request ran all of them, often more than once, before the merge queue ran them again.

**How it holds.** `changed-code.yml` gains one answer, `long_checks`, which is `'false'` for a `pull_request` event and `'true'` for every other event (merge queue, push, schedule, manual), so nothing but a pull request can skip them. Main requires these checks. GitHub counts a skipped job as passed, so a pull request can enter the queue, and the queue's ALLGREEN rule then needs each one to pass for real. Platform parity is a matrix: its documentation twin now also runs on every pull request, so the three required names still report there. `scripts/test_merge_queue_checks.py` holds the rules. Each long job skips only on that answer, the twin runs exactly when parity does not, the answer is false only for a pull request, and every workflow with a required check runs in the merge queue. It fails on main's workflows before this change (4 of 5) and passes after.

**Choices.** The two places this could have been written:
- **A trigger filter (dropping `pull_request` from those workflows):** this would leave the required checks unreported on a pull request, so no pull request could enter the queue.
- **A job-level `if` on one shared answer (chosen):** it keeps one definition of "this is a pull request" for every workflow.

**Left alone.** The release workflows (`release.yml`, `publish-managers.yml`, `notify-installer-mirror.yml`) still use the Node 20 actions; they belong to the release owner. The release archive check is not a required check, so the queue does not wait on it; it runs there and on main and nightly, and its failure shows but does not block.

**Tested.** The new test, and the three existing script tests that read the workflows (66 passed). Every workflow file parses as YAML. Each new action major's release notes were read for breaking changes: `download-artifact@v8` now fails on a digest mismatch, which is stricter, and the one download here is a zipped artifact by name; `setup-python@v7` removed `pip-install`, which no workflow uses; the self-hosted Mac runner is on 2.339.1, above the 2.327.1 the Node 24 actions need.

**Not tested yet.** Whether the merge queue actually runs each long check in full and holds ALLGREEN. The merge queue runs the workflows of the commit it tests, so this pull request's own pass through the queue is the first proof that the long checks run there in full. The second proof is a test pull request whose long check fails on purpose and must be taken out of the queue.
