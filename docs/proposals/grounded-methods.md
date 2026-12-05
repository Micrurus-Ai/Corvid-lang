# Built-in methods on grounded values

Status: proposed 2026-12-04, backend and AI session. No new syntax, so nothing for the frontend parser. Roadmap: "A built-in method on a grounded value is refused" (found by grounded reads GR-1).

## The problem

A built-in method cannot be called on a grounded value:

```corvid
for row in Chunk.where(fn (c) -> c.source == "atlas"):
    title = row.text.to_upper()        # error: no method `to_upper` on Grounded<String>
    size = row.text.length()           # error: no method `length` on Grounded<String>
```

The only way through is `row.text.unwrap_discarding_sources().to_upper()`, which drops the sources. So the natural code is refused, and the code that compiles loses the guarantee `grounded` declares. Since GR-2, every row read from a grounded table is grounded, so this is now the first thing a program that reads retrieved knowledge runs into.

An operator already does the right thing: `row.text + "!"` is a `Grounded<String>` carrying `row.text`'s sources (contagion, D1 and D4). A method is the same kind of computation and should follow the same rule.

## The design

**A built-in method called on a `Grounded<T>` is the method on `T`, and its result is grounded by the receiver's sources.**

- `row.text.to_upper()` is a `Grounded<String>`.
- `row.text.length()` is a `Grounded<Int>`, and `row.text.contains("river")` is a `Grounded<Bool>`. A condition already accepts a grounded `Bool`, so `if row.text.contains(word):` works unchanged.
- A result that is already grounded keeps one wrapper.
- A grounded argument grounds the result too, as a grounded operand does: `plain.replace(old, grounded_new)` is grounded by `grounded_new`'s sources. Both the receiver's and the arguments' sources are merged.
- Built-in methods are pure, which is already law for replay, so calling one cannot launder: the result is a function of grounded inputs and says so.
- In ordinary code the result is used as a plain value through the existing coercion. An agent marked `@grounded_pure` keeps it grounded or drops the sources explicitly.

**Not included, each refused by name as today:**
- `unwrap_discarding_sources()` keeps its meaning: it is the one method that removes the wrapper.
- A method whose result cannot carry sources through the type system today: one returning a function, a stream or a builder. These are rare on grounded values, and each is listed in the slice that builds this.
- Methods a program declares on its own records (`extend`). A user method takes its receiver as a parameter, and a `Grounded<T>` is accepted where a `T` is, so it is already callable; whether its result should be grounded is the callee's declared return type, as for any agent.

## The three tiers

- **Backend:** one rule for operators and methods. Nothing computed from retrieved knowledge silently stops being retrieved knowledge.
- **Frontend:** no wire change by itself. A route that returns the result of such a call, declared `Grounded<String>`, sends `{value, sources}` as any grounded value does.
- **AI:** a prompt can cite a cleaned-up form of retrieved text (`row.text.trim()`, `row.text.substring(0, 500)`) strictly, and the answer still names the row.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Keep refusing, require an explicit unwrap | The compiling form drops sources, so the easy path is the unsafe one. |
| Accept the call and return a plain value | Silent laundering: `@grounded_pure` would need a new recorded site per method call, and ordinary code would lose sources without a word. |
| Ground only methods that return the receiver's type | Two rules, and `length()` or `contains()` on retrieved text would still need an unwrap. |

## Slices

- [x] GM-1, built 2026-12-04. One lookup in the shared table, `builtin_method_on`, tries the receiver as written and then the type inside a grounded receiver; the checker and the lowerer both ask it. The checker wraps the result (`grounded_method_result`) when the receiver or an argument is grounded. The interpreter runs a call typed as grounded on the plain values and wraps the result with the merged sources and the least confidence. The provenance analysis counts such a call as a proven source. Native code refuses it by name (`NotNativeReason::GroundedMethod`) until GM-2, never running it with the sources lost.
  - **Found on the way:** a grounded argument to a built-in method was dropped without a record, so `@grounded_pure` did not see `text.replace(old, grounded_new)` launder a grounded value. The result is grounded now, so the strict agent is refused the silent coercion.
  - **Tests:** `a_builtin_method_on_a_grounded_value_keeps_its_sources`, `a_strict_agent_refuses_dropping_a_method_results_sources`, `every_builtin_method_grounds_or_is_refused_on_a_grounded_receiver` (walks the table, so a new method cannot be left out), `native_ability_rejects_a_builtin_method_on_a_grounded_value`, and, on SQLite and PostgreSQL, the method checks in `a_keyword_lookup_of_a_grounded_table_carries_its_rows_as_sources`.
- [x] GM-2, built 2026-12-04. Native code runs a builtin method on a grounded value when every grounded operand is a heap value, and attaches the operands' merged sources to the result ([design](#gm-2-in-detail-native-code-designed-2026-12-04)). A call with a grounded number operand stays refused by name. As built:
  - **Simpler than designed: no new IR node.** The expansion pass binds each operand of a grounded method call that is not already a local or a literal to a local, in order (`dup_drop::propagation::expand_expr`). The lowering (`lower_grounded_method`) then reads each grounded operand's pointer from its local without taking a reference, which is sound because the local is alive until the call below consumes it, and gathers its sources. It lowers the same call on plain values through the lowering its kind already has, and attaches the gathered sources to the result. The ownership analysis and every per-kind lowering are unchanged.
  - **The hook is a small stack:** `corvid_grounded_sources_begin`, `_add(operand)` and `_attach(value, kind)`. A frame per value under way, so a call made while another's sources are gathered (a lambda's, say) does not disturb it. GR-1's `corvid_grounded_field_of` is now the one-source case of it.
  - **One rule, three readers:** `corvid_codegen_cl::grounded_method_call` and `grounded_scalar` are asked by the expansion, the lowering and the driver's native-ability scan.
  - **Found on the way:** the expansion pass did not descend into `UnwrapGrounded`, the node a grounded `Bool` used as a condition is wrapped in. So nothing under it was expanded, and a failing call there was refused natively. It descends now, in `expand_expr` and in `outage_plan::hoisted_children`, which a test holds together.
  - **Narrowed:** a grounded method call in a position the expansion does not hoist from (a `match` arm body, a lambda body) with an operand that is not a local is refused at build time by name. Bind the operand to a name first.
  - **Tests:** `native_methods_on_a_grounded_value_keep_its_sources` (a chain joined natively, a boolean method deciding a branch, a grounded argument), `cdylib_grounded_string_return_exposes_attestation_handle` (a host reads one source through a chain and a grounded argument, and two sources in operand order), `gathered_sources_merge_in_order_and_nest`, and `native_ability_takes_a_method_on_a_grounded_string_and_refuses_one_on_a_grounded_number`.
- [ ] GM-4. Grounded numbers that keep their sources in native code, designed in [its own proposal](grounded-numbers-in-native-code.md). GM-4a built 2026-12-05: a native grounded number is a heap value with its own attestation, and operators carry their operands' sources. GM-4b built 2026-12-05: a method on a grounded number runs natively. A grounded number inside another value (GM-4c) is still refused by name.
- [x] GM-3, built 2026-12-04. A pattern that takes a `Grounded<T>` apart looks through the wrapper, and every name it binds is grounded by the value's sources, as a field read is: `Ok(n)` on a `Grounded<Result<Int, String>>` binds `n` as a `Grounded<Int>`, and `Doc { title, .. }` on a `Grounded<Doc>` binds `title` as a `Grounded<String>`. A pattern that binds the whole value (a name, `_`, `x @ ...`) binds it as it is. Exhaustiveness is checked on the type inside. The interpreter does the same at run time (`pattern_matches_in`), at any depth, and a destructuring statement gets it too, since it shares the pattern code.
  - **Found on the way:** a literal pattern never matched a grounded value at run time, because the literal was compared with the wrapper. `match grounded_text.contains(word): true -> ...` compiled and then took no arm. It matches now.
  - **Native code:** a `match` on a grounded value was already refused by name (`UnsupportedMatch`), so nothing runs natively with the sources lost.
  - **Tests:** `a_match_takes_a_grounded_value_apart_and_binds_grounded_parts`, `a_strict_agent_refuses_dropping_a_bound_parts_sources`, `a_match_on_a_grounded_value_must_still_cover_every_case`, and, on SQLite and PostgreSQL, a literal match on a grounded `Bool` and a record pattern on a grounded row, each bound text naming its own row.

## GM-2 in detail: native code (designed 2026-12-04)

Native code holds a grounded value as the value itself and keeps its sources beside it, in an attestation keyed by the value's heap pointer. Two facts decide the design.

**Every method is lowered in its own place.** Native code lowers built-in methods in about a dozen places (string methods, numeric conversions, lists, maps, decimals, time, bytes, tensors), and each evaluates its own receiver and arguments. Attaching sources inside each would be a dozen copies of one rule.

- **Decision: bind the grounded operands first, in the IR.** Before code generation, a call the checker typed as grounded is rewritten so that its receiver and each grounded argument are evaluated once into fresh locals. The call then reads those locals. After it, one runtime hook gathers the operands' attestations and attaches the merged result to the call's value. Every method kind gets the rule from that one rewrite, and none of the per-kind lowerings change.
- The rewrite belongs beside the existing expansions that run before ownership analysis (as the outage expansion does), so the new locals are retained and released by the same pass as any other. The IR has no statement form inside an expression, so the bindings are hoisted to the enclosing statement by the same hoisting the outage expansion uses; a call in a position it cannot hoist from (a `match` arm body, for one) is lifted or refused by name exactly as a failing call there is.

**Rejected: temporaries made during code generation.** It looks simpler to lower each grounded operand into a native variable while generating code, and lower the call against those. It is unsound. The per-kind lowerings differ in how they read a local: some consume its reference as the last use, some borrow it and leave the release to the local's scope. A temporary the ownership analysis never saw would leak under the borrowing lowerings and be freed twice under the consuming ones. Only a local the ownership pass can see is safe, which is what binding in the IR gives.

**Rejected: peeking at the operands.** Reading an operand's pointer without taking a reference works only when the operand is a plain local or a field of one. It would refuse `row.text.trim().to_upper()`, a chain, which is how these methods are usually written.

**A grounded number has no identity natively.** A `Grounded<String>` or a grounded record is keyed by its pointer, so its sources are found exactly. A `Grounded<Int>`, `Grounded<Bool>` or `Grounded<Float>` is a bare number, and its sources live in a single "most recent scalar" slot. That slot cannot say which number it belongs to: after two grounded numbers are made, only the second one's sources remain.

- **Decision: a grounded operand must have a pointer.** GM-2 runs natively the calls whose grounded operands are all strings, records, lists or other heap values, which is the common case (`row.text.to_upper()`, `row.text.contains(word)`). A call with a grounded number as receiver or argument, such as `grounded_count.to_string()`, stays refused by name. Attaching the "most recent scalar" sources to it could name the wrong source, and a wrong source is worse than a refusal.
- **The result may be a number.** `row.text.length()` gives a `Grounded<Int>`; its sources are written to the scalar slot at that moment, exactly as a grounded prompt's number result is today, so it is correct at the point of the call.
- **Filed as its own item:** grounded numbers that keep their sources natively wherever they go. It needs a different representation (a number boxed with its attestation, or a shadow table by local), and it affects operators as well as methods, so it is designed separately and not hidden inside this slice.

**The hook.** The runtime gathers the heap pointers of the grounded operands, merges their chains and takes the least confidence, as the interpreter does, and attaches the result by pointer (a string or heap value) or as the scalar result. An operand with no attestation contributes nothing. GR-1's `corvid_grounded_field_of` is the one-operand case and is rewritten to call it, so there is one merge rule. (As built it is three exports, begin, add and attach, so no array crosses the boundary; see the GM-2 slice.)

**As built, binding made peeking sound.** Once every operand is a local the ownership pass has seen, reading that local's pointer without taking a reference is safe: the local is alive until the call consumes it. So the lowering reads the sources from the bound locals before the call, and no new IR node was needed. The rejection below is of peeking at operands that are *not* bound.

**Proof to ship with it:** a parity test for each lowering family (a string method, a numeric conversion's string result, a list method), showing the same sources on both tiers through the C handle a host reads; a call with a grounded number operand still refused by name; a run with the collector at every allocation, since the rewrite adds locals.

## Non-scope

- Grounding the results of user-declared methods beyond their declared return types.
- Methods on `Tainted<T>`, which has its own rules.
