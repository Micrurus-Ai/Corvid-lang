### Imported variants are seen by every compile of a file (market readiness, item 2, the rest)

**The gap.** A sum type imported with `use` brings its variants (IV-1). `corvid check`, `run`, `build` and `serve` knew that; four other ways of compiling a file still resolved it alone, and reported a pattern on an imported variant as "not a variant in scope":

- the browser playground's multi-file check;
- the REPL's file import;
- `corvid graph`;
- the caller search behind `corvid callers`.

**Fix.** Each now resolves with the imported variants in scope. The rule for which variants an import brings (`imported_variants`) moved from the driver to `corvid-resolve`, as a refactor commit of its own, so the playground's in-memory loader calls the same function the driver does and the two cannot drift. `corvid graph`, the caller search and the REPL call the driver's `resolve_at_path`, as every command-line compile does.

**Corrected.** Earlier notes of this work said the editor's live checking did not see imported variants. It did: the language server's diagnostics go through the driver's module-aware check. A test now holds it. Hover, go-to-definition, rename and completion still resolve a file alone, so an imported variant has no hover or definition yet; nothing is reported wrongly there.

**Proof.** `a_sum_type_imported_with_use_brings_its_variants` (playground, with exhaustiveness across the two tabs), `a_program_using_imported_variants_has_a_graph`, and `variants_of_an_imported_sum_type_show_no_error_in_the_editor`. The first two fail without the fix with "`Red` is not a variant in scope". Browser and REPL suites (61), driver graph, caller and imported-type tests (26).

**Not checked.** The REPL's file import has no test of its own: it reads imports relative to the working directory, which a test cannot set without affecting others; it calls the same function as the tested paths. The other single-file resolvers (`effect_diff`, `meta_verify`, the ABI from a string with no path) compile text that has no file to import from.

**Filed.** Hover, definition, rename and completion for an imported variant in the language server.
