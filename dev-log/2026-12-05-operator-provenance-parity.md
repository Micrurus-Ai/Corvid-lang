### An operator's grounded result is recorded the same way on both tiers

Comparing the JSON form of a grounded value between the interpreter and a native binary (the test for GM-4c-2) showed two differences in how an operator's result is grounded. Neither was a JSON problem.

**Native code merged where the interpreter derives.** The interpreter records `first + second` as one `Derived` entry naming the operator (`add`) and holding each operand's chain in operand order, a plain operand's being empty. The comment on `ProvenanceChain::derived` says every tier mints operator results through it so they record identical provenance. GM-4a's native operators instead merged the operands' chains into one flat chain. The source names came out the same, which is why GM-4a's tests passed, but the recorded chain differed, and so would anything that reads it: the JSON form, a trace, replay.

- Native code now gathers each operand in order, a plain one as an empty chain, and turns them into the one derived entry (`corvid_grounded_sources_derive`).
- The operator's name comes from one function, `BinaryOp::provenance_label`, asked by the interpreter and the code generator. It replaces the interpreter's private table, so the two cannot drift.

**The interpreter did not lift unary operators.** The checker types `-count` and `not found` on a grounded operand as grounded. At run time `-count` failed with a type mismatch, and `not found` returned a plain `Bool` with the sources dropped, typed as grounded. The interpreter now runs the operator on the inner value and keeps the operand's sources and confidence, which is what native code does.

**Found and filed, not changed here:** the JSON form of a derived value lists `{"kind": "derived", "name": "add"}` and not the sources underneath, on both tiers. A UI showing where a computed number came from gets only the operator's name. The form is one the frontend reads, so changing it is a shared-contract change; it is on the roadmap for both sessions.

**Proof:** the runtime test builds a three-operand gathering with a plain operand in the middle and checks the result equals `ProvenanceChain::derived` built by hand; the interpreter test negates a grounded number and inverts a grounded boolean and checks sources and confidence; the both-tier JSON test compares a sum's sources across tiers.
