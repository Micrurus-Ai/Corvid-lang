# The Corvid Book

Sequential learning material. Read top to bottom on your first
pass; come back to specific chapters as reference later.

Look up argument and return types in the [function reference](../reference/functions.md).

## Table of contents

1. [Why Corvid](00-why-corvid.md) — the moat in three minutes.
2. [Install](01-install.md) — get Corvid on your machine.
3. [Quickstart](02-quickstart.md) — first program in five minutes.
   Then [Your first application](21-your-first-app.md): a page with a form, sign-in, an approval and a test, in one file.
4. [Tutorial: build a refund agent](03-tutorial-refund-agent.md) —
   end-to-end walkthrough exercising every shipped invention.
5. [Syntax basics](04-syntax.md) — narrative intro to the language shape.
6. [Types](05-types.md) — primitives, generics, structs, sum types.
7. [Modules and imports](06-modules.md) — multi-file projects, visibility.
8. [Effects](07-effects.md) — the load-bearing primitive.
9. [Approve](08-approve.md) — compile-time approval tokens.
10. [Grounded](09-grounded.md) — provenance-carrying types.
11. [Agents](10-agents.md) — composable program entry points.
12. [Prompts](11-prompts.md) — LLM-backed functions.
13. [Errors and Result](12-errors.md) — recoverable vs unrecoverable failures.
14. [Pattern matching](13-pattern-matching.md) — exhaustive match, destructuring.
15. [Project layout](14-project-layout.md) — `corvid.toml` and conventions.
16. [Testing](15-testing.md) — `test`, `eval`, `fixture`, `mock`.
17. [Building and targets](16-building.md) — native, wasm, server, cdylib.
18. [Replay](17-replay.md) — deterministic re-execution.
19. [Talking to the outside world](18-talking-to-the-outside-world.md) — call an HTTP service, read its JSON and store it in SQLite.
20. [Browser views](19-browser-views.md) — pages, forms and tables served to a browser.
21. [Tables](20-tables.md) — keep data: declare a table, create it, read and write rows.

## After the book

When you finish the book, the next stop depends on what you're
building:

- An HTTP backend → [guides/backend.md](../guides/backend.md).
- A persistence layer → the [tables reference](../reference/tables.md), after the [Tables](20-tables.md) chapter.
- A durable agent → [guides/jobs.md](../guides/jobs.md).
- An auth layer → [guides/auth.md](../guides/auth.md).
- Production deployment → [operations/production-checklist.md](../operations/production-checklist.md).
