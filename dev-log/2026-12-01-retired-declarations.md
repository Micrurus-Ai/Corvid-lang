### Retiring a declaration (RD-1)

`@retired("why, and what to use instead")` on a tool, prompt, agent or action keeps it working and makes each call a warning, `W0210`, at the call, naming it and the reason. Frontend agreed in review item 20. `std/rag`'s `rag_ingest`, `rag_search` and `rag_search_keywords` are the first: each names its typed-table replacement (E4c-2).

Decisions:
- **A general annotation, not a special case** for three standard-library names, so any library or application can retire what it replaces. `retired` is the word Corvid already uses for a dropped column.
- **The reason is required,** non-empty; a tool or prompt takes `@retired` alone, an agent or action among its annotations, and `retired` stays an ordinary name elsewhere.
- **Warned at every call,** in the file and through `use` or a qualified import, from the two places every call already passes: `check_call` and `check_imported_decl_call`.
- **A retired declaration calling another is not warned,** so a family is retired at once.
- **Changed from the plan:** the `[rag]` setting is not warned separately; it configures only the retired tools, whose calls already name the replacement. It goes with them in E4c-3.

**Proof:** `crates/corvid-driver/tests/retired_declarations.rs` (warnings per call with reasons, actions and prompts too, the family rule, `use` and qualified imports, `std/rag`, parse refusals, `retired` as a name) and parse evidence in `grammar_drift.rs`. `corvid check` shows the reason at the call.
