### The role an approval policy names must be able to decide

**Why.** An AI tester building its own application wrote `@approval(role: "member", ...)`, where `member` does not grant `approvals.decide` and `manager` does. `corvid check` said no errors and the server started. A request was queued, and each member who tried to approve it was refused for lacking the permission; a manager was refused for lacking the role. The approve chapter says "the role must be declared and grant `approvals.decide`", and the checker's own help says the same. The check asked only whether some role in the program grants it.

**What this change does.** The role an `@approval` names must itself grant `approvals.decide`, or the program does not compile. The error names the role and says to add the permission to it, or to name a role that has it.

**Decided.** A person can hold two roles, so a request under the old rule could in principle be decided by someone holding both the named role and another that grants the permission. A policy that works only for people who happen to hold a second role is not what a reader of `role: "member"` expects, and the documentation already states the simple rule. The simple rule is now the one enforced.

**Stability.** A program whose policy names a role without the permission compiled before and is refused now, with the line to change. It goes in the release notes under its own heading.

**Tested.** A new test: a named role without the permission is refused even when another role has it. The existing test of a role that cannot decide holds the new message and that doing what the help says compiles. The checker's 596 tests and the book's examples pass. The six example applications that use `@approval` each name a role that grants the permission, by search.

**Not tested.** The whole workspace's tests, which CI runs; an inline test program elsewhere with a split role would now fail and will show there.
