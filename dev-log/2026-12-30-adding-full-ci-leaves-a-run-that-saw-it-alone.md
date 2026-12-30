# Adding full-ci leaves a run that saw it alone

The workflow from #1627 (`full-ci-label.yml`) restarts each run of a pull request that decided without the `full-ci` label. On 30 December it restarted every run of every pull request opened with `gh pr create --label full-ci`, the case it was written to leave alone. That threw away about 25 minutes of each run, and its own job then failed as cancelled. #1632, #1636, #1638 and #1639 each showed a red "run the full suite now".

## The causes

1. It read the decision with `gh run view --job <id> --log`. That refuses while the rest of the run goes on ("logs will be available when it is complete"), so the label was never found and every run counted as deciding without it.
2. It found the workflows to look at by searching for `uses: ./.github/workflows/changed-code.yml`. Its own line holding that search matched, so it also cancelled its own run.

## What changed

- The decision is read from the finished job's own log (`repos/<repo>/actions/jobs/<id>/logs`), which can be read while the run goes on. It is fetched with `curl`. A log holds terminal escape codes, and the runner's `gh api` refuses to print them without `--allow-escape-sequences`, a flag older releases of `gh` lack. The first push of this change used `gh api`, and its own run stopped there, naming the run, without cancelling anything. Only the line the job printed counts (`<time>Z labels now: …`), not the line of the script that prints it.
- A decision that cannot be read stops this job with an error naming the run, and stops nothing else. Before, an unread decision restarted the run.
- Only a line that starts with `uses:` counts as calling `changed-code.yml`.

## Tested

- The new search, run on the repository's workflows, finds the four callers (`app-deploy-smoke`, `ci`, `demo-verify`, `reproducible-build`) and not itself.
- The new reading, with `curl`, run against real jobs: run 52746760921, still in progress, gives `labels now: full-ci`, and is left alone. Run 52742442432, from a pull request without the label, gives `labels now:` with nothing after it.

## Not tested

The workflow as a whole cannot be run off GitHub. This pull request, opened with the label, is its first real run: its "run the full suite now" should say each run "already decided with full-ci; left alone", and its `ci` run should stay on its first attempt.
