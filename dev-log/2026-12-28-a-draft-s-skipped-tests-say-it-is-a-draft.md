# A draft's skipped tests say it is a draft

Readiness item 734, found when #1519's native shard passed in 3 seconds while it was a draft.

## What was weak

`changed-code.yml` answers `code=false` for a draft pull request on purpose: a draft cannot merge, so it should not take runners. The jobs that skip on that answer only knew one reason for it, though, so the native shard told a draft's author that the change was "to documentation alone". Platform parity's stand-in said the same. A person reading the run could take a skipped suite for a passed one.

## What changed

- `changed-code.yml` answers `draft`: `true` exactly when `code` is `false` because the pull request is a draft.
- The native shard's skip step says "This pull request is a draft, so its native tests wait: they run in full when it is marked ready for review."
- Platform parity's stand-in says it waits until the pull request is marked ready. Without a draft, both say what they said before.

## Tested

- Two new tests in `scripts/test_merge_queue_checks.py` hold the classifier's new answer and both skip steps reading it. Both fail without the workflow change and pass with it, and the whole file passes (7). CI runs this file.
- Both workflows parse as YAML.

Not tested: a real draft run. The messages are seen the next time a draft pull request runs.
