# 2026-12-01: failover is declared, never inferred

**What shipped.** A `corvid.toml` catalog entry names where a failed call may move, in order: `fall_back_to = ["anthropic_deep"]`.
- Without it, a failed call fails.
- Each declared fallback is checked when the catalog is read against what the model declares it needs, and refused with the reason when it breaks it, names no model, or names the model itself.
- The order is the author's, and a fallback of the same provider is allowed.
- [Proposal](../docs/proposals/declared-failover.md).

**Why.** The runtime failed over to the cheapest other catalog model that kept the primary's constraints. An unconstrained model accepted any, so a failed call could reach an unrelated provider at another price and privacy posture, and no one had chosen it. That breaks the no-hidden-defaults rule. Filed by MP-1 on 2026-11-30, and the worst remaining weakness in section C once batch requests were done.

**Found and strengthened.** `model_is_compatible_fallback` answered only yes or no. It now gives the reason, which the load-time refusal names.

**Tests.** `corvid-runtime` `models` tests:
- only the declared fallbacks, in their order and within the primary's needs;
- an undeclared failover does not happen;
- unknown and incompatible fallbacks refused when read.

The traced failover test now declares its fallback, and the routing example's `corvid.toml` declares one.
