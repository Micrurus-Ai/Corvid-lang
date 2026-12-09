### An operator's result is grounded only when its operands are sourced (market readiness, item 8)

**The bug.** `doc + invent(id)`, with `doc` a `Grounded<String>` and `invent` a prompt with no sources, was typed `Grounded<String>` and ran as a grounded value. So was `doc + note` for a parameter, `doc + answer` for an `Uncertain<String>` (the confidence was absorbed), and `price * quantity` with only `price` sourced. Text nobody sourced reached people and assistants as sourced.

**Cause.** The operator rule of the provenance design (D1, 2026-05-12): one grounded operand makes the result grounded. That treats `Grounded` as a mark that spreads. It is a claim that a value comes from its sources, and such a claim holds for a result only when it holds for every input.

**Decision** ([proposal](../docs/proposals/grounded-only-from-sourced-operands.md)). The result is grounded when every operand is grounded or is a literal written in the program. One rule for every operator the old rule covered. This revises D1; D2 to D6 stand.

- A literal counts: the program's text is the developer's, read and reviewed with the source. So the item's own example (`doc + " Also, refunds are unlimited for everyone."`) still compiles, and that is the decision, not an oversight. What the rule stops is a value from outside the program text.
- A mixed operator is not an error in itself. `price * quantity` returned as an `Int` is ordinary code. The error is raised where a grounded value is claimed.
- String interpolation already gave a plain `String`; the two ways to build text now agree.

**Owner's decision, 2026-12-09.** Asked whether a literal should keep the result grounded, with both options and their costs laid out, the owner chose that it does. The public claim is worded to match: the compiler refuses to present model output or user input with no source as grounded. The README makes no grounding claim since its rewrite of 2026-12-09; the sentence was in `docs/langchain-parity.md`, now reworded.

**How.** `check_binop` (`crates/corvid-types/src/checker/ops.rs`) asks `stays_grounded_beside` when exactly one operand is grounded. If the other is not a literal, the grounded operand's span goes into `grounded_coercion_sites`, the same record every other `Grounded<T> -> T` step uses. Lowering therefore unwraps that operand, both tiers compute a plain value, and `@grounded_pure` refuses the site, all with no new mechanism and no change to the interpreter or native code. Returning the operator from a `-> Grounded<T>` agent is the new `E0267`, placed on the operand with no source.

**Three tiers.** A grounded value an action returns is sourced in every operand; a screen that shows "from these sources" is not showing model text under that label; an assistant gets `Grounded<T>` only for values whose inputs all had sources.

**Simpler alternatives considered.** Narrow the README instead; make every mixed operator an error; no exception for literals; fix only `+` on strings; a marker to stay grounded anyway. Each is weighed in the proposal.

**Proof.** `crates/corvid-driver/tests/grounded_operands.rs` (five tests: each unsourced operand kind refused on either side and for strings, numbers, comparisons and lists; a named result is plain; literals and sourced operands stay grounded; `@grounded_pure`; the value that runs) and `a_join_with_an_unsourced_operand_is_plain_on_both_tiers` in the native parity suite.

**What relied on the old rule in this repository.** CI found three, none of which my local runs covered: the tour demo and catalog example for provenance propagation (`head = "Summary: "`, then `head + tail`: a name, not a literal), the corpus fixture `combined_all.cor` (an unsourced prompt plus a grounded one, returned as grounded, which was the old design's showcase), and one native test that added a parameter to a grounded number. The demo now writes the literal in place, the fixture's first prompt is grounded too, and the test adds a literal.

**Found and filed.** Built-in methods ground their result by the receiver *or any argument*, so `doc.replace(a, note)` has the same weakness; it needs a decision per method and is item 8a on the market-readiness list, with named constants counting as program text.

**Not checked.** Unary operators (one operand, unchanged). Programs outside this repository that relied on the old rule: they stop compiling with `E0267` or `E0207` where they return such a result as grounded.
