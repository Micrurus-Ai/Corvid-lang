### An action's input and a route's body read an `Uncertain<T>` with its confidence (confidence on values CV-6b-2)

**Why.** A program could answer with a confidence and could not be handed one. An assistant or another service that passes on a model's answer had to drop how sure it was, and the action receiving it treated a guess as a fact. An action's parameter declared `Uncertain<T>` was also described to clients as `{ value, confidence }` while the server read a bare value.

**What changed.** A route's `body` may be declared `Uncertain<T>`, and an action's parameter declared `Uncertain<T>` keeps the wrapper through lowering. Both are read from `{"value": T, "confidence": 0.4}` by the one decoder, and the body reads what was sent with `confidence()`. A bare value there is a 400 naming the expected shape.

**Decisions.**

- *A URL does not carry one.* A route's path and query stay `E0263`, now saying why and what to do: a URL is text with no place for a confidence; take it in the body. This is the design, not a narrowing.
- *A form or a command-line flag does not either.* An action with an `Uncertain<T>` parameter is refused from a form field or a flag with the existing "send this action JSON" message.
- *The sender's number is trusted as far as the sender is.* The confidence arrives with the same authority as the value beside it; the action's `requires` decides who may send either. A gate that reads it is therefore as strong as the caller policy, which the reference says.
- *Native refuses by name*, as for the result (CV-6b-1).

**Three tiers.** Frontend: a page that shows a model's answer can send it back to an action with its confidence, typed by the generated caller. Backend: one parameter type carries both, with no second field to validate. AI: an assistant calling a declared action passes how sure it is, and a confidence gate in the action can send an unsure call to a person.

**Proof.** Interpreter: `an_actions_input_is_read_with_its_confidence`. Served over HTTP: `an_action_and_a_route_body_read_an_uncertain_value_with_its_confidence` (the action and the route each read 0.4 from what was sent; a bare value is a 400). Checker: `a_response_and_a_body_may_say_uncertain_and_a_url_may_not`. Native: the refusal test names the action taking one.

**Not checked.** A durable run started with an uncertain input, and the assistant endpoint sending one. Still open in CV-6b: a table column and a tool's or prompt's signature.
