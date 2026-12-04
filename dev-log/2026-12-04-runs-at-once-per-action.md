# 2026-12-04: One durable action can be held to fewer runs at once (DC-2)

**What shipped.** `runs at once: N` among an action's first lines, beside `assistants:` and in either order, each line at most once. At most N of that durable action's runs are busy at once, within the server's own `runs at once:`. A second run of a heavy action stays `queued`, and other actions' runs take the free slots. The proposal went to frontend development on 2026-12-03; this was built after a working day without objection.

**Where each rule lives.**
- **The range** is checked by the checker: `E0731`, which now names its owner, "server `api`" or "action `summarize_archive`".
- **Whether the action is durable, and the server's count**, are known only where the contract is decided, so `corvid serve` refuses to start, naming the action:
  - a count on an action that cannot reach a `with batch` prompt would limit nothing;
  - a count above the server's could never be reached.
- **The limit** reuses the queue's per-task lease limit. The queue already leased ready runs in order and passed over a task at its limit, so each durable action's limit is written there when serve starts. An action with no line gets the server's count, so removing a line lifts the limit an earlier start had set.

**Three tiers.** Nothing new for the frontend to read: a run waiting for its action's slot reads `queued`, as one waiting for any slot does. An assistant can start a heavy action many times without crowding out the actions people use, and it cannot change the count, which is in the source.

**Tests:**
- either order, the IR count, a second line refused, and `runs` still an ordinary name in a body;
- each refusal, including `E0731` for 0;
- serve, with `runs at once: 1` on one action: its second run waits `queued` while another action's run works beside the first;
- grammar drift evidence for `action_header_line`.
