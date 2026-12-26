# A job whose agent is gone fails and says why

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A durable job whose task names no agent and no action of the program, because it was added by hand or stored before the agent was renamed or removed, now fails at once:

- It is dead-lettered on its first attempt, whatever retries it has left, with failure kind `AgentNotDeclared` and a reason that names the task and says to restore it and run `corvid jobs retry --job <id>`, or `corvid jobs cancel --job <id>`.
- `corvid jobs run` and `corvid schedule run` print `job <id> failed and will not run again (<kind>): <reason>` for each job they dead-letter, as it happens. This includes a job whose retries ran out, which was also only counted before.
- It counts in `failed=`.

A failed job's reason never shows a secret. Every value of an environment variable whose name ends in `_KEY`, `_TOKEN`, `_SECRET` or `_PASSWORD` is replaced with `<redacted>` before the worker stores the reason or prints it. `corvid jobs dlq` and `corvid jobs inspect` replace them too, for records written before this release.

The `result:` line has a new count, `waiting=`:

| Before | Now |
| --- | --- |
| `result: succeeded=N failed=N skipped=N total=N` | `result: succeeded=N failed=N waiting=N skipped=N total=N` |

`waiting=` counts the runs released to wait for something outside the program, such as a provider's batch. These were already counted under `skipped=`, which no longer counts anything else. `skipped=` is still printed, with the same number as `waiting=`, for at least two releases and at least six months, as [what may change, and how you will be told](../stability.md) promises for output read by programs. After that it will be removed.

Both engines behave the same: with `[jobs] run = "native"`, the compiled job runner still records `skip` for such a job, and the worker dead-letters it the same way.

## Why

Such a job was counted as `skipped` and nothing more. It stayed leased until its lease ran out, and was then taken and skipped again for as long as the worker ran. Work someone asked for silently never happened.

## Who is affected

- A script that reads `skipped=` from the `result:` line. It keeps working for now. Move it to `waiting=` before `skipped=` is removed.
- A queue holding a job for an agent the program no longer declares. The next worker run dead-letters it and prints why. Restore the agent and requeue it with `corvid jobs retry`, or cancel it with `corvid jobs cancel`.
