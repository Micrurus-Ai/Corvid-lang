### The book walks through an approval on a route, and stops teaching a keyword that does not exist

**Why.** The approval part of the outsider dry run (market readiness item 65). The book's Approve chapter showed `approve` only before a `dangerous` tool call. Its section "With human approval" told the reader to write `await_approval RefundDecision(...)`. The language has no such statement. A newcomer asked to make one action wait for a person would have typed it and been refused.

**What changed.**
- That section is replaced by "A person approves it: approval on a route". It has one complete program: a help desk whose ticket is closed as refunded only after a manager approves.
- It names the four things the compiler asks for (`approve`, `requires authenticated`, the `identity` block, `@approval(...)`) and says what each `@approval` value decides.
- It walks through trying it locally with `corvid serve --dev-sign-in`: the `202` receipt, the requester refused as approver, the manager's approval and the result, and denial.
- It says plainly that there is no page for the approver yet (item 66).

**Found while working, fixed in its own commit.**
- `docs/guides/auth.md` opened by saying `@requires` and `@approval` were "post-v1.0 ergonomic sugar". Both are in the language. The opening now says what is declared in source and what is not.
- `docs/operations/production-checklist.md` asked for a "first `await_approval` round-trip". It now describes the round trip without the keyword.

**Found and filed, not fixed.** `docs/recipes/README.md` teaches syntax the language does not have throughout (`let`, `checkpoint`, `@max_wall_time(5m)`, `await_approval`) in `corvid` fences that no test compiles. It is too large for this slice and goes on the list.

**Decisions.**
- *The program is the one that was run.* Every response quoted in the chapter is what the server answered in the dry run.
- *The `@approval` table says "recorded with each request"* for the risk, data, cost and reversibility values, because that is what the code does with them today. It does not claim they are enforced.
- Three tiers: the section shows the backend's `approve` and the browser's sign-in and CSRF token. It does not cover an assistant's call waiting for approval; that belongs with the actions chapter.

**Proof.** `book_snippets_compile` compiles the chapter's new program. Before this change the chapter had no compiled program for this path, only an uncompiled fragment with the missing keyword.

**Not tested here.** The quoted responses were copied from the dry run of the same program, not re-run after the chapter was written. The fragments of shell and output are not checked by any test.
