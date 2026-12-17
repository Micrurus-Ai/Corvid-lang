### A change to documentation alone skips the checks that read none

**Why.** On 2026-12-16 nothing merged for about five hours. GitHub's free plan runs 20 jobs at once; every push to a pull request started about 35; 24 pull requests were open, and more than 50 runs were queued. Seven of twelve waiting pull requests changed only documentation and ran the same jobs as a change to the compiler. The owner asked for this change.

**What changed.** One small workflow, `changed-code.yml`, decides whether a pull request changes anything but documentation: `docs/**`, `dev-log/**`, `learnings/**`, or a Markdown file at the top of the repository. For such a pull request, `ci`, `app-deploy-smoke`, `demo-verify` and `reproducible-build` skip the jobs that read no documentation. A skipped job reports as skipped, which main's required checks accept, so the branch rule is unchanged.

**What still runs for documentation alone,** because it reads documentation: the workspace tests (they compile every page's examples and hold the generated references), the signed-artifact launch gates (claims, `core-semantics.md`) and the effect-system gates (`docs/internals/effect-spec`).

**It can only err toward running everything.** A push to main, a manual run, a list of files that cannot be read, a list as long as GitHub will give (3,000), and a failure of the deciding job itself all run every job: the jobs skip only on the exact answer `false`. A renamed file counts under both its names. A Markdown file outside the top of the repository counts as code: the benchmark results are checked against a fresh run, and an example's README is built into the binary.

**The platform-parity trap.** That job is a matrix, and main requires its three names. A matrix job skipped as a whole reports one check under its unexpanded name, so main would wait for ever (pointed out by the session that runs the macOS runner). A twin job with the same three names and one step answers for a documentation-only change, on GitHub's Linux runners, so the project's Mac is not used for it.

**A correction.** The first description of this change to the owner said the three other workflows hold no required check. They hold five. They are skipped job by job, as `ci`'s are, and not by a path filter on the workflow, which would have left those five checks waiting for ever.

**Tested.** The deciding script's rule, run locally against nine lists of files (a page and a dev-log entry; the top README; a page with a test; a benchmark result; an example's README; a workflow; an empty list; a folder named like `docs`; a data file under `docs`): each answered as intended. This pull request changes workflows, so it runs every job, with the new job in front.

**Not tested.** A documentation-only pull request cannot run these workflows until they are on main: GitHub takes a pull request's workflows from its own merge with main, and one that carries these files is not documentation-only. The first documentation-only pull request after the merge is the proof; it is watched, and if a required check waits, the change is reverted the same hour. The YAML was not parsed locally.

**Not done here.** The native shard of the workspace tests (about 20 minutes) still runs for documentation; skipping one leg of that matrix needs the same twin, and is on the list. Splitting the slowest shard is also still to do.
