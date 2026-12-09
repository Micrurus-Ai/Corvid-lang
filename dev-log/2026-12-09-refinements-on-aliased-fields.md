### A refinement on an aliased field is held to the alias's target (market readiness, item 9)

**The bug.** `type Cents = Int`, then `amount: Cents where between(0, 100)`, was refused: "refinement `between(0, 100)` requires an Int field, but the field is `Cents`". An alias is its target everywhere else, and the docs say so.

**Cause.** The check that a refinement fits its field compared the type's *written name* with `Int`, `String` and `List`. It never asked what the name stands for.

**Fix.** `refined_type_name` in `crates/corvid-types/src/checker.rs` follows the alias to its target before the comparison: through a chain of aliases, and into the module that declares one imported with `use`. Fields, variant payload fields, table columns and parameters all go through it, since they share the one check. A refinement that does not fit the target is still refused, and the message now names the target (`String`) and not the alias.

Nothing else needed to change: a constant out of range is a compile error and a computed one stops the run where the record is built, because both read the declared refinement and the value.

**Three tiers.** No design choice here; the refinement declared once on the aliased field is the one the form, the write and an assistant's call are held to, as for any other field.

**Proof.** `crates/corvid-driver/tests/alias_refinements.rs`: four tests (one alias and two deep, `Int` and `String`; a computed value at run time; a parameter and the refusals that must stay; an alias imported with `use`). All four fail without the fix. Checker suite 613, `refinements_hold` 5.

**Not checked.** An alias reached through a module name (`money.Cents where between(...)`): the check reads a plain or generic type name, as it did before. The form validation a browser receives for such a field was not run in a browser; it is derived from the same declared refinement.
