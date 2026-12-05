### A built-in method on a grounded value keeps its sources (grounded methods GM-1)

A built-in method could not be called on a grounded value: `row.text.to_upper()` was "no method `to_upper` on `Grounded<String>`". The only way through was `.unwrap_discarding_sources()` first, so the natural code was refused and the code that compiled dropped the sources. Since GR-2 grounds every row read from a grounded table, this was the first thing a program reading retrieved knowledge ran into. Found by GR-1.

**Now:** a built-in method called on a `Grounded<T>` is the method on `T`, and its result is grounded by the receiver's sources, as an operator's already is.
- `row.text.to_upper()` is a `Grounded<String>`, and `row.text.length()` is a `Grounded<Int>`.
- `row.text.contains(word)` is a `Grounded<Bool>`, which a condition already accepts.
- A grounded argument grounds the result too: `text.replace(old, grounded_new)` carries `grounded_new`'s sources. Before, a grounded argument to a method was dropped without a record, so `@grounded_pure` did not see it.
- A result that is already grounded keeps one wrapper.
- A method whose result cannot carry sources (a function or a stream) is not found on a grounded receiver, so it is refused by name, as before.
- `unwrap_discarding_sources()` is unchanged: it is the one method that removes the wrapper.

**Design choices:**
- **One lookup, in the shared table.** `builtin_method_on(receiver, name)` tries the receiver as written and then, for a grounded receiver, the type inside it. The checker and the lowerer both ask it, so they cannot disagree about which calls look through a grounded receiver. A method the table gives `Grounded<T>` itself, such as `to_json`, stays that method.
- **The interpreter needs no new instruction.** A call the checker typed as grounded runs on the plain values, and the result is wrapped with the merged sources and the least confidence of the receiver and the arguments.
- **The provenance analysis follows.** A built-in method call on a grounded value, or given a grounded argument, is a proven source, so it can be returned from an agent that promises a grounded result.
- **A test walks the table.** For a receiver of each kind, every method either grounds or is refused, so a method added later cannot be left out of the rule by accident.

**Proof:**
- On SQLite and PostgreSQL, a method chain on a grounded row's text gives a grounded result naming that row and no other, a grounded `Bool` decides a condition, and a grounded length is a grounded number.
- Checker tests: methods in a strict agent, a grounded argument, plain use in ordinary code, the strict agent's refusal, and the table walk.

**Narrowed:** native code refuses such a call by name (`NotNativeReason::GroundedMethod`), so the program runs on the interpreter. Native code would otherwise have run the method and lost the sources. Native support is filed as GM-2. Matching on a grounded `Option` or `Result`, such as the result of `grounded_text.parse_int()`, is filed as GM-3.
