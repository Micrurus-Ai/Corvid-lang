### A native route guard may call a tool (GR-2)

GR-1 ran guarded routes natively but refused a guard that can fail, such as `lookup(question) > 2 -> careful`. The guard calls it placed before the prompt were pushed after the expansion had run, so no slot test followed them.

**Now:** `choose_route_arm` passes its chain of `if` statements through `expand_block`, like any statements. A guard call in an `if` condition is hoisted and followed by the slot test, so a failing guard unwinds like any failing call: to the enclosing `try`, out of the agent, or, in a library, to the host. The refusal is gone.

**Proof:** `a_route_guard_that_calls_a_tool_runs_natively` routes by `lookup_or_fail(question) > 2`. `answer("why")` takes arm 0 on both tiers. `answer("")` makes the tool fail inside `try ... else`, and both tiers take the fallback (`because|fallback`). The native run releases every allocation with the collector at every allocation. Native prompt JSON (7), driver (257), native parity (306) and outage expansion (4) pass.
