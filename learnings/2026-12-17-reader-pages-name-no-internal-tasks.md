# The README, the reference, the guides and the book name no internal task

2026-12-17

The pages a reader reads named the project's own pieces of work: "Roadmap: [Phase 20b]" links to a roadmap that names no phases, "shipped (slice 46g)", "Shipped (33S1)", "Status: B04 in progress", "Read scopes for 41E1", "gated on `35V2-P41-I-post-v1.0-connector-syntax-sugar`". None of these told a reader anything. Each such line now says what is true today:

- **The feature catalog** (`docs/reference/invention-catalog.md`) drops a "Roadmap:" line that pointed at a phase of finished work. Where work is still open, the line names it as the backend and AI roadmap does ("Roadmap: Complete HTTP client in backend-ai-roadmap.md").
- **The proof matrix** (`docs/reference/inventions.md`) says "Shipped", or "shipped 2026-07-14", in place of the work's code. A note that said a grant's revocation waits "until B11-4" is gone, because that work is done.
- **The grammar** (`docs/reference/grammar.md`) keeps every rule; only its comments changed.
- **Standard library pages** give the date a module shipped in place of the phase that shipped it. Where they quoted a native refusal that named a phase, they now quote what native code says today ("a JSON value is not compiled to native code yet").
- **Pages that were out of date** now say what runs today: a table column may hold `Decimal` or `Bytes` (`decimal.md`, `cryptography.md`), and a built program reads and writes a table's row, with queries and `atomic:` refused by name (`tables.md`). The types chapter of the book shows `unwrap_or` and `is_some` as working code, not as planned syntax.
- **Guides** say "not built yet" where a guarantee was "gated on" a task.

A test reads every page under `docs/reference/`, `docs/guides/` and `docs/book/`, and `README.md`, and fails on any phase, slice or task code it finds. The project's own records (`dev-log/`, `learnings/`, the roadmaps, and `docs/proposals/`, `docs/archive/`, `docs/roadmap/`, `docs/launch/`, `docs/internals/`, `docs/meta/`, `docs/releases/`, `docs/phases/`) are histories of the work and keep its names.
