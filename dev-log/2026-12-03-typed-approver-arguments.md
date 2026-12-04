### Approvers read their arguments typed, and money exactly (OA-2)

An approver loaded from source could read an approval's arguments only as JSON text, in `ApprovalArgs.values`, and the budget only as a `Float`. A policy that compared a refund to 500 parsed text and compared floats. Now each approval can have an agent of its own that reads the arguments as their types ([proposal](../docs/proposals/one-approver-evaluator.md#oa-2-in-detail-typed-arguments-and-exact-money)).

```corvid
agent approve_issue_refund(site: ApprovalSite, amount: Decimal, order_id: String, ctx: ApprovalContext) -> ApprovalDecision:
    if amount > 500.00:
        return ApprovalDecision(false, "refunds over 500 need a person")
    return ApprovalDecision(true, "small refund")
```

**Now:**
- **One agent per approval.** `approve IssueRefund(...)` is decided by `approve_issue_refund`, the label in snake case, by the one rule `corvid_types::approver_agent_for_label`. `approve_site` decides every approval with no agent of its own. An agent named `approve_...` is a policy.
- **Checked when it loads.** In a library, each per-site agent is checked against the approval it decides: the same argument names, order and types, or loading is refused, naming what the approval passes. An agent for an approval the library never asks for is refused, listing the approvals it does. With no `approve_site`, an approval left without a policy is refused, naming the agent to write. Outside a library, as in `corvid approver simulate`, each argument is still decoded as its declared type when it arrives.
- **Decoded by the one decoder.** The interpreter decodes each argument with `json_to_value`, the decoder every tool result and model reply goes through, so a `Decimal` arrives as its exact digits. A value of the wrong type, or a different count, is an error naming the argument.
- **Exact budget.** `ApprovalContext.budget_remaining_usd: Float` became `budget_left: Option<Decimal>`, `None` when there is no budget, where the `Float` held `NaN`. A policy written for the old field fails to load, naming it.
- **A failing approver denies.** An approver that fails, such as a type mismatch, now denies the approval with the failure as its rationale. Before, the failure was dropped and the approval went to the host callback as if no approver were loaded.

**Found and fixed on the way (own commits):**
- The ABI listed every argument of an approval not tied to a tool as `arg_N: String`, whatever its type. Each is now listed with its checked type, named by the variable it passes.
- An approver's safety check read the overlay a host lists, whose `dangerous` mark is cleared, so an approver that itself asks for an approval was never refused. It now reads the approver's own agent.
- A library asked its host, before an agent ran, with the agent's arguments while naming the approval, and recorded the pre-approval under them. When the two differed, the record never matched the approval and stayed at the front of the queue. The check now asks with the approval's own arguments when the approval passes the agent's by name, so the answer is the one the approval finds.

**Filed:** a denied approval inside a compiled library aborts the host process (native code traps when `corvid_approve_sync` returns false); that is part of [a library never takes its host down](../docs/proposals/library-failures-return.md). In a library, an approver sees an empty site and no budget, because no C entry point carries them; that is also why the design's "budget as decimal text in the C API" was not built. Both are on the roadmap.

**Decisions:** one agent per site over a generated record per site (a type declared nowhere in the approver file) and over typed accessors on `ApprovalArgs` (read by position, wrong only when an approval arrives). The budget field is renamed rather than retyped, so `None` replaces the `NaN` sentinel and an old policy fails visibly.

**Across the tiers:** a policy gating an assistant's action reads that action's typed inputs, the amount as money. The approval queue already shows each argument by name; the per-site agent takes the same names.

**Proof:** `approval_bridge.rs` in `corvid-native-runtime` (12): typed arguments with exact comparison at `500.00` against `500.01`, wrong type and count, a missing policy named, `budget_left` at `0.25`, `0.24` and `None`, the old field refused, and an approver that asks for approval refused. `cdylib_catalog.rs` (10): in a built library, a per-site agent with the wrong argument type and one for an unknown approval are refused at load, and a matching one approves `vip` and returns `ApprovalRequired` for a guest. `approval_contract.rs`: typed label arguments.
