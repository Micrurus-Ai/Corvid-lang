# A built program's job runner refuses every approval

Readiness item 316, reported by Desktop while it built 347 (#1282).

## What was wrong

A worker with `[jobs] run = "native"` starts the program's compiled job runner for each job, and the runner inherits the worker's environment. The runtime chose its approver from that environment. With `CORVID_APPROVE_AUTO=1` it approved every approval a job reached, including an untrusted MCP server's call and an `approve` statement, with nobody deciding. Without the variable it asked its standard input, which the worker closes, and printed an approval card first. The interpreter's worker refuses every approval a job reaches (#1282).

## What changed

`approval_exports::chosen_for_this_run` picks a run's approver ahead of the program's own. It already did this for a held run and for a served request. It now returns `ProgrammaticApprover::always_no()`, the interpreter worker's approver, for a run bound to a durable job (`CORVID_JOB_QUEUE` and `CORVID_JOB_ID`, read from the runtime the run is bound to). Both an untrusted MCP call and an `approve` statement come through it, so neither reads `CORVID_APPROVE_AUTO` in a job, and no card is printed.

Desktop offered two fixes: remove the variable when the worker starts the runner, or give the runner an approver that does not read the environment at all. I took the second. Removing the variable in the worker would leave the runner trusting whatever environment it is started with by anything else, such as a person or another tool. Deciding inside the runtime covers every way the runner can be started.

## Found and filed

- **318.** A module `corvid add mcp` writes does not build to native code. It builds its arguments with the JSON builder, which native code refuses by name, and `[jobs] run = "native"` counts the builder's tools as the program's own. So the native case of the test calls `mcp_call` with the arguments written as text.
- `corvid run` on the native tier did not pass the project's `corvid.toml` to the binary, so the binary looked for one beside itself in the build cache and did not see the project's MCP servers. It answered "MCP server `explainer` is not configured" where the interpreter answered. This is fixed in its own pull request. This test takes its reference answer from `corvid run --target interpreter`.

## Tested

- `a_job_runs_with_its_projects_settings::a_jobs_mcp_calls_answer_alike_on_both_tiers_and_the_environment_approves_nothing` runs the same jobs on the interpreter and as the compiled job runner, each with `CORVID_APPROVE_AUTO=1` set on the worker. On both, the trusted server's call answers what `corvid run --target interpreter` answers, and the untrusted call is refused with "approval denied for MCP call `explain` on untrusted server `reviewed` (mark it trust = "autonomous" in corvid.toml to skip approval)". With the fix taken out, it failed on the compiled tier: the untrusted call's job answered the server's reply. That is Desktop's finding.
- Desktop's two tests in the same file still pass.

## Not tested

- An `approve` statement in a native job. It goes through the same `chosen_for_this_run`, but no test runs one.
- That no approval card is printed by the compiled runner. The worker does not pass on the runner's output for a job that succeeded, so the test's check for "approval requested" reads only the worker's own output. With `always_no` the terminal approver is never reached, so no card is written.
