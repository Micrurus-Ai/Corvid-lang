# 2026-12-10: an approval policy that cannot work says why

An `@approval(...)` that names a role the `identity` block does not declare now gives one error, with the reason in its first line and the fix in its help:

```text
[E0108] error: the approval policy on route `/refund` names the reviewer role `manager`, and role `manager` is not declared in the identity block
  Help: declare the role and let it decide approvals; under `roles:` in the identity block, write `manager: "approvals.decide"`
```

Before, it printed "invalid approval policy on route `/refund`" twice and told you to add a policy you had already written.
