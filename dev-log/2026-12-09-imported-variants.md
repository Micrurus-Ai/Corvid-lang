### A sum type imported with `use` brings its variants (market readiness, item 2, first slice)

**The gap.** `import "./lib" use Color` gave the importing file the name `Color` and nothing else. `Shade(3)` was an undefined name, `Shade(n) ->` too, and `Red ->` matched everything until item 1 made it an error. A sum type could be shared across files only through a constructor function and a matching function per variant.

**What changed.** [Proposal](../docs/proposals/imported-sum-type-variants.md). Importing a sum type with `use` brings its variants, written as in the declaring file. They are built (`Red`, `Shade(3)`) and matched (`Shade(n) ->`) with payload types checked against the declaration in the other file, and a `match` over the type is checked for exhaustiveness. `use Color as Hue` renames the type only. A variant name two sides bring, two imported types or an imported type and a local declaration, is `E0329` at the import.

**How.**

- *Module loader.* The resolver handles one file and learns only that `Color` is imported. The loader reads the variants from the parsed declaring file and hands them to a new resolver entry point, `resolve_with_imported_variants`. The root file's direct `use` targets are parsed for this before the root is resolved; modules get theirs from the already loaded graph, so a module that imports the type from another module has its variants too.
- *Resolver.* Each imported variant is a variant symbol recorded with its type's name in the file and its index.
- *Checker.* One lookup, `variant_of`, answers "which type and declaration does this variant belong to" for local and imported variants; construction, patterns, coverage and exhaustiveness all use it, and payload field types are read in the declaring module.
- *Lowering.* An imported variant is mapped to its type's id in the merged program.
- *Interpreter and native code.* Unchanged, as expected: both build and match a variant by owner type and index. Confirmed by a both-tier test with nothing leaked.

**Decisions.** In the proposal: variants come with the type, one way per import style, no per-variant import list, and a clash is an error and never a precedence rule.

**Found.** The driver's four path-aware compile entry points resolved the root with the plain resolver; the two that compile a bare string with no path still do, since a string has no imports to read. The language server, the browser's multi-file path and the REPL's source import call the plain resolver too: an imported variant there is still `E0328`. Filed below.

**Proof.** `crates/corvid-driver/tests/imported_sum_types.rs` (eight tests: the report's program, payload variants with no catch-all, a missing variant named across files, wrong payloads refused, a misspelled imported variant suggested, the rename, both clashes, a module importing from a module); `imported_variants_are_built_and_matched_on_both_tiers` in the CLI suite, interpreter and native.

**Not checked.** The WebAssembly backend. A variant whose payload is itself an imported type. A type imported through a package or the standard library.

**Still open in items 2 and 3.**

- The module form: `lib.Red`, `lib.Shade(3)`, and the "is private" message it gives today (item 19).
- `Color.Blue` passing the checker (item 3).
- The language server, the browser's multi-file compile and the REPL's source import resolving with imported variants.
- `Color()` with no arguments accepted for an imported sum type, and a `use` of a name the module does not export skipped in silence.

**Found while testing.** The exhaustiveness check took apart every column of its pattern table, including one that every arm takes whole. With imported types now looked into, a `match` over an imported record that contains itself (a customer whose referrer is a customer) overflowed the compiler's stack. A column every arm takes whole is no longer taken apart, the standard rule, in its own commit with a test over a self-containing type declared in the same file. Whether that same-file shape could overflow before this change was not checked.
