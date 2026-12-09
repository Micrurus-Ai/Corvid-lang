### An action answers an `Uncertain<T>` with its confidence (confidence on values CV-6b-1)

**Why.** An action declared `-> Uncertain<String>` was served as the bare text, while its application contract, OpenAPI entry and TypeScript caller all described `{ value, confidence }`. The client was typed to a shape the server never sent, and an assistant calling the action could not see how sure the answer was.

**What changed.** An action's declared result type keeps `Uncertain<T>` through lowering, as a route's response does. Everything that writes an action's result uses that one type, so `POST /actions/<name>`, a durable run's stored result, the assistant endpoint and `corvid act` all answer `{"value": T, "confidence": 0.62}`. A sure value returned from such an action is written with `"confidence": 1.0`.

**Decisions.**

- *Only an action, not every agent.* An agent nothing serves is compiled natively today with an `Uncertain<T>` signature read as `T`; keeping the wrapper on every agent would take that away for no reader. An action is the declaration that says "this result leaves the program", so it is the one that keeps it.
- *Native refuses by name.* `corvid build` names the action: a compiled value has no confidence to write until CV-4, and `1.0` would be a wrong answer.
- *Considered: a flag on the action beside an erased type.* Two facts that can disagree, and every writer of a result would have to consult both. The return type is already what every writer reads.

**Three tiers.** Frontend: the generated caller's type now matches what arrives, so a page shows "70% sure" from the action's own reply. Backend: no second action or field to carry the number. AI: an assistant that calls the action reads the confidence with the answer and can decide to ask a person.

**Found.** The mismatch above came in with CV-6a (#379), which taught the TypeScript client and OpenAPI the pair for every place the type is named, an action's result included, while the server still sent the bare value there. It is on `main` only, not in v0.2.1. Fixed here.

**Proof.** Interpreter: `an_actions_result_is_written_with_its_confidence` (the action writes the pair; the same body under a plain agent writes the value). Served: `an_action_answers_an_uncertain_value_with_its_confidence` over HTTP against `corvid serve`, with a model's answer and with a sure value. Contract: `an_actions_result_is_described_as_the_pair_it_answers`. Native: `an_action_answering_uncertain_is_refused_natively_by_name`.

**Not checked.** A durable run's stored result and the assistant endpoint were not called in a test; they read the same return type. An action's input declared `Uncertain<T>` is still read as a plain `T`; it and a route's body are the next slice.
