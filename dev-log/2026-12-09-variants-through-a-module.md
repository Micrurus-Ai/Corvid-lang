### A module's variants are built and matched through its name (market readiness, items 2 and 19)

**The gap.** With `import "./lib" as lib`, `lib.Red` and `lib.Shade(3)` said "declaration `Red` in the module imported as `lib` is private; mark it with `public`". A variant has no visibility of its own, so nothing the author could write fixed it. In a `match`, `lib.Shade(n)` did not parse. A program that imported a module whole could hold a value of the module's sum type and could neither build one nor take one apart.

**What ships.** Slice IV-2 of [an imported sum type's variants](../docs/proposals/imported-sum-type-variants.md):

- `lib.Red` and `lib.Shade(3)` build a variant of a public sum type the module declares. The arguments go through the same check as `Shade(3)` (`check_variant_fields`), read in the declaring module.
- The same two forms are patterns, nested anywhere a pattern goes. Exhaustiveness is checked against the type's declaration, so a variant added in the module makes a `match` in another file incomplete.
- A variant of a type the module keeps private is "declaration `Hidden` ... is private": the type, which is what `public` goes on. `lib.Green` in a pattern, where no type has a `Green`, is the new `E0266`. `lib.Shade` with no arguments says to write `lib.Shade(...)`.

**How.** The checker finds the variant through the module (`variant_in_module` in `checker/sum_variants.rs`) and records it in `imported_calls` as `ImportedCallKind::Variant { index }` on the owning type's id, under the span of the expression or of the pattern's variant name. Lowering turns that into the `EnumConstructor` call and the `IrPattern::Variant` both tiers already build and match, with the type's merged id from `imported_def_ids`. The interpreter and the native code generator did not change. The resolver leaves a module-qualified pattern alone: nothing in it is a name of the file, and it binds nothing.

**Grammar.** `pattern` gains `IDENT '.' IDENT` and `IDENT '.' IDENT '(' pattern, ... ')'`. A dotted name in a pattern meant nothing before, so no program changes meaning. `lib.Name @ p` and `lib.Name { ... }` are parse errors that say what the form is.

**Three tiers.** The backend's sum type is the single declaration; a screen or an action in another file that imports the module matches on it with the compiler checking every case, and an assistant's typed action result of that type is taken apart the same way. Nothing new is exposed to an assistant.

**Simpler alternatives considered.** Only the `use` form (already shipped): a file that imports a module whole to avoid name clashes would then have no way to write its variants, and the error it got could not be acted on. `lib.Color.Red`: a third spelling, and the variant-through-its-type form is refused everywhere else (`E0265`). The module form mirrors how every other member of a module is written.

**Proof.** `crates/corvid-driver/tests/module_qualified_variants.rs` (six tests: build and match with payload, nesting, a module using the form on its own import, exhaustiveness, each refusal by name, arity and field types) and `variants_written_through_a_module_run_on_both_tiers` in `crates/corvid-cli/tests/check_validates_imports.rs` (interpreter and native, with the allocation count balanced). The first test's program failed before the change with the "is private" error.

**Found and strengthened.** The "is private" message named the variant for a variant of a private type too; it now names the type in every position.

**Not checked, and still open.** `lib.Color.Red` (a variant through a module and its type) is not given the `E0265` message. A bare payload variant in a pattern (`lib.Shade` with no fields listed) is accepted and matches any `Shade`, as the unqualified `Shade` is; both should require their fields or `(_)`. The language server, the browser's multi-file compile and the REPL's file import still resolve a file without the variants brought by `use`; that is the rest of item 2.
