# 2026-12-01: The REPL carries a function from one turn to the next

**What shipped.**
- **A lambda bound at the prompt is kept:** `add_step = fn (x: Int) -> x + step` is carried into later turns as a `(Int) -> Int` parameter. `corvid_types::type_source` now writes function types, in the `(A, B) -> R` spelling the grammar already had (slice 45j).
- **The rule:** a function is carried only when its body uses built-in operations alone, and so does every value it captured. Built-in operations here are arithmetic, comparisons, built-in methods, field reads, indexing, literals, options and results, other lambdas, and calls of function-typed locals. `crates/corvid-repl/src/carried_function.rs` holds the rule.
- **What is not carried says why:** "`notify` is not kept for later turns: it calls `send`, and a function carried to a later turn may use only built-in operations yet." A lambda with unannotated parameters has an unknown type, so the REPL asks for annotations: `fn (x: Int) -> x * 2`.

**Decisions.**
- **Why only built-in operations.** A later turn's effect analysis, approval checks and cost estimate cover the turn's own body. A carried function that called a tool would make that call in the later turn with none of those checks seeing it, because the call was checked only where the lambda was written. Its body also names declarations by the IDs of the compile that made it. Carrying only pure functions keeps every later turn exactly checked. The stronger form is on the roadmap: re-declare the function from its source in each turn, or carry its effects in its type.
- **Captured values are followed.** That covers closures, lists, maps, records, enum payloads, options, results and grounded values. Weak references, partial values, resume tokens and streams are refused by name, because the walk cannot see inside them. A value that contains itself stops the walk at a depth of 64.
- **Simpler alternatives considered.** One was carrying every function untyped, as the REPL did before 2026-11-29, which typed it as `Nothing`. That would hide its calls from the checker. The other was refusing all functions, which is the behavior being replaced.

**Found and strengthened.** A record with a closure in a field was already carried between turns, because its type is the record's name, and nothing checked the closure inside it. The same rule now applies to every value carried, not only to functions.

**Across the tiers.** This change is REPL-only. The rule that a value moving between checked units must not hide calls from the receiver also applies to any future feature that sends a closure across a boundary: a job, a page action or an agent tool.
