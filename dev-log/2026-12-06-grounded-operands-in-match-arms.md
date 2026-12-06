### A `match` arm works on a grounded value it has not named

**Why.** In native code an operator or a built-in method on a grounded value reads the value's sources from a name. In a statement the expansion pass binds each operand to a name first, so the author never sees it. A `match` arm has no statement to bind in, so `row.size + 1` or `row.label.trim().length()` in an arm was refused by a built binary, with a message asking the author to name the value first. The interpreter ran it. Checked on both tiers before building: the gap was native.

**What was built.** An arm whose body holds such an operation is lifted into an agent of its own, by the lifting an arm that can fail already has (`outage_lift`). The lifted agent's body is `return <the arm's body>`, a statement, so the expansion names each operand there as it does everywhere else. One predicate, `needs_bound_operands`, says which arms these are.

**Decision.** Considered: (a) teach the native operator and method to hold an unnamed operand in a temporary of their own; (b) lift the arm. (a) puts a second ownership path beside the one the ownership pass already checks, for one position. (b) adds no new path: the arm becomes an ordinary agent, whose arguments, ownership and failures are already handled, and the scan and the lowering both see the lifted program, so they cannot disagree. The cost is one call per such arm.

**Not done.** The same inside a lambda body, which the roadmap item also named. Native lambdas are narrow today; it is filed as its own item.

**Three tiers.** AI: provenance survives a `match` on a model's answer in a compiled service without the author working around the compiler. Backend: one more program that no longer needs the interpreter. Frontend: nothing new.

**Proof.** A both-tier test: an operator on a grounded field and a method chain on one, each in two arms, compared by their JSON forms with sources across tiers, with the leak count. The code generator's unit tests, the outage expansion tests and the scan tests pass.
