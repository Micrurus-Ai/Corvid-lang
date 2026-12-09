### `Color.Blue` is refused by the checker, with what to write (market readiness, item 3)

**The bug.** `Color.Blue`, with `Color` imported, passed the checker: an imported type's name typed as unknown with no error, and a field of unknown is unknown. The program then failed on both tiers, with "bare top-level declaration reference" on the interpreter and "field access requires a record" natively. The checker must never accept what no backend runs.

**Fix.** A variant written through its type's name, `Color.Blue` or `Color.Shade(3)`, is `E0265`: "`Color.Blue` is not how a variant is written: write `Blue`" (or `Shade(...)`). It applies to an imported type and to one of the same file, which used to say "`Color` is a type, not a value" with a hint about tools and prompts. An imported type's name used as a value on its own is now `E0205`, as a local type's is; it was accepted in silence.

**Decision.** One way to write a variant ([proposal](../docs/proposals/imported-sum-type-variants.md)): on its own, wherever its type is in scope. `Color.Blue` is the form people coming from other languages try first, so the error says what to write and never just "not a value". Not made a second spelling: a variant would then be written two ways.

**Proof.** `a_variant_written_through_its_type_is_refused_with_what_to_write` (imported, payload, same file; each compiled before) and `a_types_name_still_calls_its_methods_and_is_not_a_value` (`Note.from_json(...)` still works). Checker suite 613, driver suite 935.

**Not checked.** A type reached through a module name (`lib.Color.Blue`).
