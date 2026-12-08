### A `try` catches an outage from a `parallel:` arm in native code (TE-3g)

A native build refused a `try` around an agent whose `parallel:` block had an arm that could fail. Nothing was missing in the code it would compile:
- each arm is already one call of the agent it was lifted into (native parallel arms NP-3c);
- the runtime raises the first failed arm's outage in the running agent's slot at the join;
- the expansion tests the slot after the block.

Only the outage plan still read an arm's call as unhoisted, from before NP-3c, and refused the `try`. It now reads each arm as a hoisted call, blocked only if its agent is.

The refusal message for a call that still cannot unwind named lambdas and `parallel` statements, which mostly no longer refuse. It now names what still does: an `atomic` block, or a lambda in a program with no `try`.

**Proof:** `an_outage_in_a_parallel_arm_is_caught_by_the_try_around_its_agent`, under the leak detector. With the plan change reverted, the build is refused with the old message, which I confirmed by reverting it.

With TE-3f, every `try` the interpreter catches is now caught natively, apart from a call in an `atomic` block. The roadmap item is closed.
