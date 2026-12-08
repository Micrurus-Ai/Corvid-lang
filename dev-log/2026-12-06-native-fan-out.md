### `parallel for` in a built binary (native parallel arms NP-4, dynamic fan-out FO-4)

**Why.** A fan-out is how an application runs an agent over any number of inputs within a written limit. It ran on the interpreter only, so any program with one could not be built into a binary: the tier picker sent the whole program to the interpreter, and `corvid build` refused it by name. This was the last interpreter-only piece of the parallel work on the launch track.

**The design: the body is an agent, the item is a slot.** A `parallel:` arm is already lifted into one call of an agent taking the locals it reads, so native code runs every arm through one entry signature, `fn(env, out)`. A fan-out's body is lifted the same way, into an agent taking the item and the locals the body reads. The parent stores those locals in one environment and leaves the item's slot empty. The runtime entry, `corvid_parallel_for`, copies the environment per item, puts the item in its slot, and runs the entry through the group runner a `parallel:` block uses, at most `limit` at a time. The results are a new list in the items' order.

Alternatives considered:

- *A closure object per item.* It needs a heap value and a release rule for each item, and a second way to call an arm. The lifted agent needs neither: the body's arguments, failures and ownership are an ordinary agent's.
- *A loop in generated code that starts tasks.* It would put the scheduler's rules (the limit, the first failure in input order, cancellation past an irreversible step) in generated code beside the runtime's copy. One runner keeps one copy.

**Failure.** A fan-out can always fail, so the outage plan counts it like a failing call: the expansion pass hoists it into its own statement followed by the test that unwinds. The first failed item's outage is raised in the agent's own slot at the join, and the results of the items that finished are released. A `try` around the agent catches it exactly. The limit and budget refusals are not outages: they stop a binary, and a library's host reads them as the call's status.

**Ownership.** The expansion binds the items to a name before the fan-out, which reads it without owning; the name's own drop comes after the join. The body's reads of the agent's locals are borrows, as a `parallel:` arm's are, and the item is never a local of the parent, so the dataflow leaves it out.

**One copy of each rule.**

- The two refusals are worded once, in `parallel_group::fan_out_limit_message` and `fan_out_over_budget_message`; the interpreter's errors now call them.
- "Is this the shape lifting leaves" is one function, `outage_lift::lifted_call`, read by the lift, the plan table, the lowering and the tier picker, so the scan and the lowering cannot disagree about which fan-outs are native.
- The budget check multiplies one item's exact `Decimal` worst case, carried in the plan as text, so a fan-out that fits to the cent is let through on both tiers and one a cent over is not.

**Three tiers.** Backend: a service with a fan-out builds into one binary. AI: an assistant's action that fans out over inputs keeps its limit, budget and replay when compiled. Frontend: nothing new in this slice; a compiled run reports through the same group as the interpreter, and the watched-run test of that is FP-5, still open.

**Proof.** `tests/parity/fan_out.rs`, each program on both tiers under the leak detector: results in the items' order; a body that is any expression, over computed items, and one that never reads its item; counted items and counted results sharing a captured `String`; no items; a failing item; a `try` that catches a failed fan-out and leaks nothing; the limit's reason; and runs waiting at once up to the limit (`at most 3` against `at most 1`). `a_native_fan_out_records_and_replays` records a compiled fan-out as one group and replays it to the same output and trace shape.

**Found.**

- The driver's test asserted that a native build refuses a fan-out; it now asserts the tier picker takes one.
- `NotNativeReason::FanOut` has no source form that reaches it today, because a fan-out's body is a block and cannot sit in a lambda. It stays as the named refusal for a body the lift did not reach, rather than a wrong build.
- FP-5 (a watched run of a compiled action shows its fan-out's progress) is narrowed in the fan-out proposal to what remains: the test.
