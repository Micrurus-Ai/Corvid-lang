### A calc as a field's refinement, on the interpreter (calc Phase 2, slice 1)

**Why.** A field could be refined by a range only. Any other rule lived in code, in as many copies as the program has tiers. The [proposal](../docs/proposals/calc-refinements.md) makes a `calc` the rule: `sku: String where valid_sku else "Use the format SKU-123456"`.

**What changed.**

- **Syntax.** `where <calc>` and an optional `else "<message>"`, on a record's field and a variant's payload field. `Refinement` gains `Calc(CalcRule)`: the name, where it is written, the message, and the calc's definition once lowered. `Refinement` is no longer `Copy`.
- **Checker.** A rule must be a calc declared in this module that takes one value, of the field's type, and returns `Bool`. Each way of getting that wrong has its own message. The checker records which calc each rule names, and lowering puts it in the IR; the name is resolved once.
- **Interpreter.** `Interpreter::hold_field` replaces the four direct calls to `hold_refinement`: a struct literal, a record constructor, a variant constructor and a field assignment. A range is held as before. A calc rule is run on the value. A refused value stops the run with `RuleRefused`: the field, the author's message, the value, and the rule's name.
- **The compiler evaluates constants against the rule.** A constant expression that builds a record of a type with a calc rule is now among the expressions the Phase 3 pass runs, and `RuleRefused` is one of its certain failures, so `Order("sku 1", 2)` is a compile error with the rule's message.
- **A rule cannot hang or crash a run.** It runs under 1,000,000 steps and at most 16 nested calls; past either, the run stops with an error naming the rule.

**Never unchecked.** A calc has to be run, and three places hold refinements with nothing that can run one. Each now refuses, by name:

- The JSON decoder (`refinement_violation`) refuses every value of a calc-refined field. It used to fall through to "no check" for any type but `Int`, `String` and `List`, which for a calc rule would have decoded a `Bool` or a record unchecked.
- The interpreter's own sync check (`refinement_breach_of`) had the same fall-through and now refuses too.
- The native decode plan refuses to be written for such a field, and a native build of a program with one is refused (`NotNativeReason::CalcRefinement`), saying it runs on the interpreter.
- `Refinement::admits_int`, `admits_text` and `admits_length` answer `false` for a calc rule, so a check that has not learned to run a rule refuses instead of passing.

**Narrowed, by name, with the widening scheduled in the proposal's slices.**

- A parameter cannot be refined by a calc yet (slice 2); the checker says so and offers a range.
- A value of a calc-refined type cannot be decoded yet (slice 2): request bodies, forms, tool arguments, model replies, table rows.
- The rule must be declared in the module that uses it; an imported calc is refused with "declare a calc here that calls it".
- `else` on the range forms arrives with slice 2.
- The application contract states no bounds for a calc rule (slice 3 names the rule and its message).

**Design.** Considered a wrapper type carrying a message for every refinement form. Not done in this slice: it changes every match on a refinement in eight crates at once, and the range forms' messages are not needed to make a calc rule correct. The two bound helpers added to `Refinement` (`int_bounds`, `length_bounds`) replaced four hand-written matches in the cost analysis and the browser bounds.

**Three tiers.** This slice is the backend's half of "one rule, every tier": the rule exists, is enforced wherever code builds a value, and is refused wherever it cannot yet be enforced. The assistant and the browser get it in slices 2 to 5.

**Tested.** A value built by a record constructor, a record literal, an update of one, a variant constructor and a field assignment is held to its rule, with the author's message and with the default; a constant that breaks a rule is a compile error; seven ways a rule can be malformed are each refused with their own message; a rule that never finishes ends the run by name; a native build is refused by name; the decoder refuses a calc-refined field for six kinds of value. The parser and grammar drift suite, the decoder's, the checker's and the related interpreter and driver suites were run.

**Public proof, and a gap closed.** The invention shipping contract asks for a catalog entry, a tour demo and a proof-matrix row with the code. `calc` had none: Phases 1 and 3 merged without them, which was my omission. This slice adds them for the whole capability: `corvid tour --topic calc` (a calc, the compiler running it, a calc rule, and a "try this" that makes the compiler answer `E0269`), the catalog entry "Calcs the Compiler Runs", and its row in the proof matrix. The entry states what is refused by name until its slice lands.
