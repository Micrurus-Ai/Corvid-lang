# Who may perform an irreversible effect?

Proposal only. No checking or execution rules change here.

## Decision

Require an explicit trust choice on every effect that declares `reversible: false`. Ultimately, reject a missing choice at the declaration, even if today's only caller asks for approval. A second tool can use that effect tomorrow. Use the existing trust spelling.

A shop can send a receipt automatically after a sale, but requires a person to pay a refund. Neither operation can be recalled.

```corvid-fragment
effect send_receipt:
    reversible: false
    trust: autonomous

effect send_money:
    reversible: false
    trust: human_required

tool pay(recipient: String, amount: Float) -> String dangerous uses send_money

agent refund(recipient: String, amount: Float) -> String:
    approve Pay(recipient, amount)
    return pay(recipient, amount)
```

The proposed diagnostic for a missing choice reads “The effect `send_receipt` cannot be undone. In `send_receipt`, write `trust: human_required` for a person to approve it, `trust: supervisor_required` for a supervisor, or `trust: autonomous` to allow it without asking.” Use the declared name in the actual message, without inferring an English description. An explicit confidence policy keeps its existing escalation rule. Document that it permits automatic dispatch above its threshold.

## Alternatives

* **Require approval every time.** Easy to explain, but a receipt sent after every completed sale would need someone waiting. Authors would have an incentive to omit the irreversibility declaration, losing cancellation protection.
* **Leave approval to the tool author.** Today the [trust check](../../crates/corvid-types/src/effects/trust.rs) and [dangerous call check](../../crates/corvid-types/src/checker/call.rs) can both be absent. An accidental omission looks exactly like a deliberate decision.
* **Require an explicit choice.** A reviewer can see the decision next to the consequence. A free-text justification alone cannot tell the runtime whether to wait. Teams can record why a receipt is automatic in a comment without adding a new policy language.

## Interpreter and native code

Check each source declaration before composition can erase whether trust was written. Resolve imports against their defining module. An unrelated trust setting on another effect cannot fill a gap. Apply the existing strongest trust rule over all effects and preserve the independent `dangerous` gate. Even an autonomous effect cannot cancel another requirement. Preserve the matching approval label, arguments and scope checks. An action's risk description grants no permission.

Both paths must consume the same checked decision. The interpreter and compiled program should call the same runtime approval check before dispatch. Denial, expiry or an unavailable required approver must leave the tool untouched. A build that cannot enforce a required policy must refuse that tool by name. Keep the existing irreversible cancellation boundary at dispatch, after permission. A replay must never repeat the payment.

## Migration

Follow [stability](../stability.md). Existing applications may deliberately send receipts unattended. Warn at the declaration for at least two releases and six months, retaining behavior and describing the choice in release notes. Offer a formatter rewrite only after the author selects a policy. Never insert an autonomous choice or a new human gate silently. Keep the warning until a supported migration exists and the compatibility window has elapsed.

## Delivery

1. Check direct and imported declarations, including unused declarations. Test omitted trust, explicit autonomy, conditional escalation, both approval tiers and mixed effects. Require identical diagnostics from checking and building.
2. Run one fixture through the interpreter and a built executable against a counting test tool. Compare the approval requests, decisions and dispatch counts for a receipt, a refund, a refused refund and a dangerous tool with autonomous trust. Require exactly one dispatch for a granted operation and zero for a refusal. Exercise the same policy through an action called from a page and an assistant.
3. Ship migration support before making omission an error. Changes to approval storage, approver selection, rollback and new grammar are outside this proposal.
