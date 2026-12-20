# A rule native code cannot check stops the build

**What.** Native code checks a `where` rule on a field or parameter in `emit_refinement_check`. It measures the pairs it knows: `between` on an `Int`, `len_between` and `not_blank` on a `String`, and `len_between` on a `List`. Any other pair of rule and type returned without a check. So a value the interpreter stops would have been kept unchecked by a built program. That pass-over is now a refusal to build, naming the rule and the type: "native codegen does not yet support: checking the rule `between(1, 50)` on a `String`; run it with `corvid run`".

**Nothing that builds today changes.** The checker (`refinement_problem`) admits exactly the four pairs above, and native code handles all four, so no program the checker accepts reaches the refusal. This was checked against the checker, not assumed. What the refusal holds is the next rule: the Decimal bounds proposal adds a rule on a new type, and its native check must be written before a program using it can build. Until then the build is refused, never quietly unchecked.

**Tested.**
- New: `parity/refinements.rs` `a_rule_native_code_cannot_check_on_its_type_stops_the_build`. It checks a real program, swaps `between(1, 50)` onto a `String` parameter in the IR (a pair the checker refuses), and expects `corvid build`'s code generator to refuse, naming both. Before the change the same test built a binary and failed; after it, it passes.
- All of `corvid-codegen-cl`, including every parity test, and all of `corvid-driver`; `corvid verify --corpus tests/corpus` exits 1 only on the deliberate fixture.

**Not tested.** The refusal's wording through the `corvid build` command line: no program the checker accepts reaches it, so it is held at the code generator.
