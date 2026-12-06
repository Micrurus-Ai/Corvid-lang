### A grounded or an untrusted value as the index itself

**The gap.** `payees[choice]` with an untrusted `choice`, and `tags[rank]` with a grounded `rank`, were refused by the checker ("expected `Int`"). The author had to write `trusted(choice)` even to read an item for display.

**The rule.** The index or key chooses what is read, so it marks the read as an operand marks an operator's result. An untrusted index makes the read untrusted; a grounded index grounds it, with the index's sources after the list's and the lesser confidence.

**Why this is the safe direction.** In `payees[choice]` every payee may be trusted text, yet whoever wrote the page picks which one is paid. Accepting the index and returning a plain item would hand untrusted content a way to choose a dangerous call's argument. The read is untrusted, so `pay(payees[choice], ...)` is refused, and `trusted(choice)` is the one place the choice is vouched for.

**Checker.** The index and the map key have their wrappers taken off before the `Int` or key-type check, and the wrappers join the target's on the result. The proven-source analysis counts a read a grounded index chose as grounded, as it counts an operator with one grounded operand.

**Interpreter.** A grounded index is unwrapped and its provenance merged after the target's.

**Native.** An untrusted index already lowers on the plain type (it joined `untainted_operation` with the index slice). A grounded index is refused by name by the existing rule for a grounded number held by something other than a name or an operator, and runs on the interpreter. Filed.

**Three tiers.** AI: a model's or a page's pick from a list of trusted options stays marked as the pick it is, so an assistant cannot be steered into a dangerous call by choosing among safe-looking values. Backend: the read works without a `trusted(...)` when nothing dangerous follows. UI: nothing new.

**Alternatives.** Keeping the index refused was the other safe option; it forced `trusted(...)` on harmless reads, which teaches authors to write it by reflex. Marking only the taint and dropping a grounded index's sources was rejected as laundering in the other direction.

**Proof:**
- Checker: an item an untrusted index or key chose is refused as a dangerous call's argument; `trusted(choice)` is the way through; a grounded index grounds the read and satisfies a grounded return; text as a list index is still refused.
- Interpreter: `tags[rank]` carries the list's sources then the rank's, and the program is not native-able.
- Native: a binary reads an item by an untrusted index with every allocation released.
