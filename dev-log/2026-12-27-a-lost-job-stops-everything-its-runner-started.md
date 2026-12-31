# A lost job stops everything its runner started

**What.** When a worker of `corvid jobs run` loses a job's lease, its native executor now kills the job runner with every process the runner started. On Unix the runner is started as the leader of its own process group (`process_group(0)`), and a lost lease kills the group with `SIGKILL` (`libc::killpg`). Readiness 714, filed and done here; 716 and 718 filed.

**Why.** The lease is there so a job is not done twice to the end. The job lease's slice (#1467) killed the runner alone and left this call site without a test, as its dev-log says. A runner waiting on a tool's command or a Python host left that process running on a job that was now another worker's.

**How.**

- `output_while_leased` now hands the lease's signal to `output_until(command, lost)`, a function a test can drive with any future. It spawns the runner with its output piped, as `Command::output` did, waits with `wait_with_output`, and on `lost` kills the group before the wait is dropped (dropping it kills the runner, as before).
- The group is killed while its members still hold its id. Even when the runner itself has exited and been reaped, a process it started still holds the group, so the id cannot name another group.
- `libc` is added to `corvid-cli` for Unix only; it was already in the lock file through other crates.
- Desktop's note that `block_on` needs the worker's runtime to be entered is now a comment on `output_while_leased`.

**What changes for a user.** A job runner no longer sits in the terminal's process group. Ctrl-C at `corvid jobs run` asks the workers to drain, as before; the runner is no longer interrupted by the same Ctrl-C, so its job finishes, as it does on the interpreter's executor. A closed terminal's hang-up does not reach the runner either; that, with `SIGTERM` and `SIGKILL` of the worker (which never reached it), is 716.

**Alternatives.** Running `kill -KILL -<group>` as a command was considered: it costs a process at the moment the stop must be sure, and fails if `kill` is not on the path. Walking the process tree to find descendants was rejected: a process that has re-parented itself is missed. A pipe the runner watches for its worker's end is the stronger design for 716 and needs the runtime's side too, so it is its own slice.

## Tested

- `a_lost_lease_stops_every_process_the_job_runner_started` (unit, Unix): a runner that starts `sleep 300` and waits; the lease is lost once the child's id is written; the child is gone within ten seconds. Seen failing with the process group removed ("the process the runner started is still running"), passing with it.
- `a_run_that_ends_gives_what_it_wrote`: standard output, standard error and the exit status of a run that ends.
- `corvid-cli` integration tests that run real job runners, after this change: `native_jobs`, `a_long_job_keeps_its_claim` (both engines), `a_jobs_trace_names_its_program`, `a_job_runs_the_agent_its_schedule_names`, `a_job_runs_with_its_projects_settings`, `jobs` and `schedule_run`: 38 passed, none failed.
- The launch check passed.

## Not tested

- Windows: it is not built there by this change beyond the `cfg`, and CI's Windows jobs do not run `corvid-cli`'s tests (readiness 77).
- Ctrl-C and a closed terminal with a native job running were not tried by hand.
- The lease being lost through a real queue with a native runner: the signal is tested in the runtime, and this function with a stand-in future; nothing joins the two in one test.
