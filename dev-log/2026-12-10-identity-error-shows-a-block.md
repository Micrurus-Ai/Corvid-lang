### The error that asks for an `identity` block shows one

**Why.** The approval part of the outsider dry run (market readiness item 67). A route that `requires authenticated` in a program with no `identity` block got "add an `identity <name>:` block declaring the sign-in providers". It named the block and showed nothing of it. The syntax was in `docs/guides/auth.md`, which the message did not mention, and a block with a provider alone is refused in turn for having no first-login policy.

**What changed.**
- E0704 (a route) and E0709 (an action) now show the smallest block that compiles, with its `provisioning:` choice, say what `first_login: open` means and how to admit invited people only, and name `corvid serve --dev-sign-in` for trying it with no provider account.
- The block is one constant, `SMALLEST_IDENTITY_BLOCK`, used by both errors.

**Decisions.**
- *The example states a choice, and says so.* Who may become a user is a decision the source must state, so no example can avoid choosing. It shows `open`, the one that runs with nothing else set up, and the next sentence gives the other.
- *The help is several lines.* Every other help is one line. A block cannot be shown on one line in a form a person can copy, and the earlier style ("`traces:` then, indented, ...") describes syntax in prose. The block prints outside the error's left border, which keeps it clean to copy.
- Three tiers: the same help reaches the terminal, the editor and a coding assistant asking the compiler what is wrong; the block it shows is what gives the browser its sign-in routes and an assistant its verified caller.

**Proof.** `identity_error_shows_a_block`: both errors carry the block, and the block, pasted into the program that got the error, compiles. The second test fails if the grammar of the block ever changes without the help changing.

**Not tested here.** The tests were not run against the old help text; they name a constant that did not exist. The full workspace suite was not run locally.
