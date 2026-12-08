### `Uncertain<T>` is written in a signature (confidence on values CV-3b)

**Why.** A program could read a confidence only where the prompt was called. A helper given the answer saw a plain `String`, which has no `confidence()`, so any code that wanted to act on how sure the model was had to sit in the agent that made the call.

**What changed.** `Uncertain<T>` is a name a program writes in the parameters and return type of a `fn` or an `agent`, and on a local. A plain value fits such a parameter at confidence 1.0, so a helper is tested with a literal.

**Where it is refused, and why by name.** Everywhere a value crosses JSON, `E0263`: a record or variant field, a tool, a prompt, a route, a table, a store, a connector operation, a fixture and a mock. The design gives `Uncertain<T>` the JSON form `{"value", "confidence"}` in a later slice (CV-6). A route that declared it today would be served as its value and change shape then, so the position is refused until the form exists. This is a narrowing, stated in the reference and scheduled.

**One enumeration.** The refusal rides on `record_signature_types`, the sweep that lists every signature position for lowering and fails loudly when one is missing. Each position now says whether it may hold `Uncertain<T>`, so a new position cannot be added without deciding.

**Nesting.** Around `Grounded<T>` or itself, and inside `Grounded<...>`, it is refused where the type is resolved: a grounded value carries its confidence in its grounding, and a value has one confidence.

**Alternatives.** A flag on the checker saying "an uncertain type is allowed here" set around each resolution: several resolution paths resolve the same reference, so the flag would have to be right in each. Refusing on the resolved type in the one sweep needs no flag.

**Three tiers.** Backend and AI: confidence-aware helpers and agents compose. Frontend: nothing yet; a screen gets the number with the JSON form.

**Proof.** `uncertain_is_written_in_a_signature_and_on_a_local`, `uncertain_is_refused_by_name_where_it_has_no_form_yet`, `uncertain_is_not_nested_with_the_other_wrappers` (checker) and `a_helper_reads_the_confidence_of_its_parameter` (interpreter). Checker, lowering, interpreter, resolver and syntax suites (1,279) and the driver's unit tests (262) pass.

**Found.** `Tainted<T>` is listed among the checker's generic type names, but the resolver does not know the name, so a program cannot write it. Left as it is: an untrusted value is made only by a source, and `trusted(...)` is the only way out. Noted in the proposal.
