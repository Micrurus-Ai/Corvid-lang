### The book says who may call an action, and shows approval behind a button

**Why.** The AI tester on 0.2.4 learned `requires anyone` from a compiler message, because every action in the book has `requires permission(...)`. It learned that `@approval` goes on an action the same way. And the browser chapter's "posts `value` as the action's whole input" read as if a program could post a bare `4` (issue #684, readiness items 150 and 153).

**What this change does.**
- The browser chapter lists the four forms of `requires` with who each lets in, and says what a program sends an action as JSON: a record's own fields for an action with one record parameter, otherwise an object with one field per parameter.
- The approve chapter gains "On an action, behind a button": the policy on an action and a `button_for` that asks for it.

**Tested.** The test that compiles the book's examples passes (6 of 6). The two JSON shapes and the action with `@approval` behind a button are the ones the tester ran against the published 0.2.4.

**Not tested.** The new fragment in the approve chapter is a fragment and is not compiled by itself; `requires role(...)` on an action is taken from the compiler's own message and was not run.
