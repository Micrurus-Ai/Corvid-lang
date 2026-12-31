# Main tests the newest merge

**What was wrong.** Every commit on `main` had a full run of its own in four workflows, and a run waiting for a runner was never replaced by a later one. At 10:25 UTC on 31 December, 39 `ci` runs stood on `main`: 9 begun and 30 waiting, the oldest since 02:24. Twenty pull request runs waited beside them, and so did that night's test release, queued since 09:47.

The rule was made on 19 December for two sessions that were to push straight to `main`, where nobody has tested a commit before it lands. They use the merge queue instead: of the last 400 commits, 398 came through it, tested in full first.

**What changed.** Of the runs for commits the merge queue made, one is kept waiting, the newest, which covers every merge before it. A run that has begun is left to finish. A commit pushed straight to `main` still has its own run. GitHub is the committer of what the queue merges, and that is what tells them apart; an edit made on GitHub's site directly on `main` counts as the queue's too, and the rules of the branch do not allow one.

**Done by hand the same day.** The waiting runs of older merges were cancelled, 28 of `ci` and 25 of the other three workflows, each for a commit the queue had tested. Any can be run again.

**Lost.** A red run on `main` now covers every merge since the last green one, so each is read before the newest is blamed. And a release can be tagged only on a merge that had a run of its own. Mac named both; they are in [working in parallel](../docs/internals/parallel-backend-sessions.md#pushing-to-main).

**Tested.** The four files read as YAML, and the expression was read against GitHub's documentation of `push` events. Whether GitHub groups the runs so is seen only once this is on `main`.
