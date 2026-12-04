# 2026-12-02: A program declares `traces:` once across every file it loads

**What changed.**
- **Before:** `traces:`, which says whether a served program records people's requests, was checked one file at a time. A module the program imported could declare its own `traces:`, and nothing said that only the serving program's declaration is ever read.
- **Now:** the checker looks at every loaded module (`module_resolution.all_modules`). When the program declares `traces:` and an imported module does too, the program's declaration is refused (`E0723`), naming the module and saying it is never read.
- **Who asked:** frontend development, at L3a.

**Docs:** the observability guide and the grammar reference.

**Tests:** `traces_across_modules.rs` refuses a second declaration in an imported module, naming it, and accepts one declaration across the program. The checker's 543 tests pass.
