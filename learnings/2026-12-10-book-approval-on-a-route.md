# 2026-12-10: the book shows how one action waits for a person

The [Approve](../docs/book/08-approve.md#a-person-approves-it-approval-on-a-route) chapter now ends with a complete program in which a route's own write waits for approval, and how to try it on your own computer with `corvid serve --dev-sign-in`.

What to know:

- `approve Name(args)` can guard your own code, not only a tool call.
- A route that can reach an `approve` needs `requires authenticated`, an `identity` block, and an `@approval(...)` policy. The compiler names each one that is missing.
- The request is answered `202` with an id; a person with the policy's role approves or denies it, and the held request then runs.
- There is no `await_approval` statement. Earlier pages that used it were wrong.
- There is no page for the approver yet (market readiness item 66).
