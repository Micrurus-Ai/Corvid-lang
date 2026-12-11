### The recipes page teaches the language that exists

**Why.** Market readiness item 70. `docs/recipes/README.md` was six patterns in `corvid` code blocks, and none of them compiled. They used `let`, `checkpoint`, `await_approval`, `@max_wall_time(5m)`, `@retrieve_top_k`, `@host.payment.refund`, record literals with bare braces, and `try ... on error retry`. A reader who pasted the first recipe got an error on its first line. The page is linked from the docs index and the guides index as the place for patterns to copy.

**What changed.** The page is rewritten as five patterns that compile: answers with citations, a typed decision from a model, a dangerous tool behind approval, a rule of your own on a field, and rows stored without losing someone else's change. It joined the list of pages whose `corvid` blocks a test compiles, so a recipe cannot go stale silently again. The two index pages describe what is there now.

**What was dropped, and why.** Checkpoints inside an agent, a model chosen by `requires` clauses, a local-model fallback and an audit log written from source. Each showed syntax that does not exist. Where the capability exists under other syntax (durable jobs, model routing with `route:`), it is in the book and the guides; a recipe for it belongs here once it is written against the real surface and compiles.

**Proof.** `book_snippets_compile` compiles all five. Run against the old page, it fails, naming four of the old blocks; with the new page it passes.

**Not tested here.** The recipes are compiled, not run. Each is adapted from a program a test or a book chapter already compiles, and one (tables) from a program that was run for the tables chapter.
