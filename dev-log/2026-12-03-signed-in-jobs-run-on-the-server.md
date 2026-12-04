# 2026-12-03: Work done as a person runs on the server (B11-5b)

**Decision.** A local `corvid jobs` worker keeps running as no one. Background work done as a person runs on the server, as a run started by `corvid act --server <url> --token-file <file> <action> ...` with a grant the person made. It is durable when the action is, survives restarts, and is checked against the grant and the person's authority at every step. `corvid jobs enqueue` of an action that requires a signed-in caller is refused, and the refusal names that command.

**Considered and rejected:** carrying the grant id into the local queue, with `corvid jobs run` opening the server's auth store to check it at each run.
- It would be a second place that holds a person's authority, outside the server that revokes it.
- It would be a second way to do what a run already does.

**Changed:** the refusal and the worker module's doc now point at `corvid act --server`. The CLI reference, the proposal (B11-5 done) and the roadmap are updated. The Windows token-file access-list check is filed as its own roadmap item.

**Test:** `enqueue_checks_an_actions_payload_and_leaves_other_tasks_alone` checks that the refusal names the command.
