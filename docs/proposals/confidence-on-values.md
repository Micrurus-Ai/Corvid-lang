# Confidence on values

**Status:** proposed 2026-12-06. The direction was decided by the owner the same day: confidence keeps riding on values, built so that it does not limit the language. This proposal is how. Two parts are grammar shared with the frontend (the type's name and the JSON form). They were posted for review on 2026-12-06 in the [frontend review file](frontend-review-2026-12-06.md), item 1, with building to start on 2026-12-08 unless frontend development objected. No answer had been written by then, so building starts with CV-2; the frontend session can still object, and the surface is then revised on both sides. CV-1 was built on 2026-12-06 (#291).
**Owner:** backend (Claude Code, Windows session).
**Roadmap:** "A prompt declared with a plain answer hands back a grounded value" in [backend-ai-roadmap](../backend-ai-roadmap.md).

## The problem

A model's answer has a confidence: what the prompt's effect declares (`confidence: 0.9`), lowered by what the model reported and by how far an ensemble's members agreed. The language already acts on it. A tool marked `trust: autonomous_if_confident(0.8)` asks a person when its arguments are less sure than that; `progressive` asks a stronger model; `min_confidence` stops a stream.

Today the interpreter carries a value's confidence by wrapping the value as *grounded* with no sources. That wrapper is the one that means "this value has a proven source", so a value whose type says `Verdict` can be a grounded `Verdict` at run time. The type and the value disagree, and every reader that trusts the type is wrong about it:

```corvid
prompt review(change: String) -> Verdict:
    ensemble [a, b, c] vote majority
    """Review {change}"""

agent main() -> String:
    return review("the patch").to_json()     # fails when the members disagree
```

Surveyed 2026-12-06, the wrapper:

- **fails the strict JSON writer**, so `.to_json()`, a `corvid serve` response, an action call's answer, a JSON table column and an undo record can all fail on a value that is exactly what its type says plus a confidence;
- **is never equal to a plain value**, so `answer == "yes"` inside a record, `list.contains(answer)` and a map lookup by such a key miss silently;
- **spreads**: a field, an item or a pattern binding read out of a wrapped value is wrapped too;
- **exists on one tier only.** A native binary attaches the prompt's declared confidence, never the model's own, and attaches nothing to a plain-typed answer, so the confidence gate reads 1.0 natively where the interpreter reads 0.6;
- **cannot be read by a program.** Only the runtime sees it.

It also breaks a rule the language states elsewhere: nothing but a source makes a `Grounded` value.

## Why the checker has to know

A plain `Int` in native code is eight bytes of number with nowhere to keep a confidence. Native code can carry one only if the compiler knows, at each expression, that this value has one, and lays it out accordingly, as it already does for a grounded number. So a carrier the two tiers share has to be visible in types. That is also what makes the feature stronger than it is today: once the checker knows which values carry a confidence, it can refuse a program that loses one where it matters, at compile time.

## The design

Written in a realistic program:

```corvid
effect model_answer:
    confidence: 0.9

prompt classify(ticket: String) -> Priority uses model_answer:
    """Classify {ticket}"""

tool page_on_call(priority: Priority) -> String uses paging:
    trust: autonomous_if_confident(0.8)

agent triage(ticket: String) -> String:
    priority = classify(ticket)            # Uncertain<Priority>
    if priority.confidence() < 0.5:        # a program can read it
        return "needs a person"
    return page_on_call(priority)          # the gate reads the argument's confidence
```

1. **A model's answer is `Uncertain<T>`.** A prompt declared `-> T` is called at type `Uncertain<T>`, as a call with a `data: grounded` effect is already called at `Grounded<T>`. Nobody writes the wrapper to get it. A grounded answer carries its confidence in the grounding it already has; `Grounded<T>` is not wrapped again.
2. **It is a `T` wherever a `T` is wanted.** `Uncertain<T>` is assignable to `T`, silently, as `Grounded<T>` is. The checker records each such place and the value is unwrapped there, so a value is wrapped at run time exactly where its type says so and nowhere else. A program that never mentions confidence compiles and reads as it does today.
3. **Operations carry it, by the rule sources follow.** An operator, a built-in method, a field read, an index, a loop item and a pattern binding on an `Uncertain<T>` give an `Uncertain` result at the least confidence of what went in. This is the lifting grounded and untrusted values already have, extended to one more wrapper; `and`, `or` and `if` accept an `Uncertain<Bool>`.
4. **A program can read it.** `value.confidence() -> Float` on an `Uncertain<T>` or a `Grounded<T>`. On anything else it is a compile error, since a plain value has none.
5. **A program can keep it across a call.** A parameter, a field or a return type may be written `Uncertain<T>`. A parameter written `T` receives the plain value, as a `String` parameter receives a grounded text without its sources.
6. **Losing it on the way to a gate is refused.** Dropping a confidence is silent in ordinary code. In an agent that can reach a tool with a confidence gate, converting an `Uncertain<T>` to a plain `T` is a compile error that names the tool, unless it is written out as `value.ignoring_confidence()`. A gate that could be skipped by passing the value through a plain parameter would not be a gate. This is the rule `@grounded_pure` applies to sources.
7. **Both tiers lay it out the same way.** In native code an `Uncertain<T>` is laid out as a `Grounded<T>` is: a heap value whose attestation is kept by its address, a number or a boolean in a cell. Its attestation has a confidence and no sources. The model's reported confidence is what is attached, on both tiers.
8. **As JSON it is its value.** An `Uncertain<T>` written where a `T` is declared is the `T`. Where a route, an action or a record field declares `Uncertain<T>`, it is `{"value": T, "confidence": 0.62}`, the shape a grounded value has with `sources` in place of `confidence`.

## Alternatives considered

- **Take confidence off values.** The smaller change, and it matches native code today. Refused by the owner's decision: an answer's uncertainty following it through the program is a capability, and the confidence gate depends on it.
- **A separate run-time wrapper every reader looks through.** It fixes the interpreter and needs no checker change. It cannot work natively, where a plain number has nowhere to carry it, and it leaves "which values have a confidence" unknown to the compiler, so the gate rule above could not exist. Each reader is also a place to forget the wrapper, which is how this bug happened.
- **A side table keyed by the value's identity,** as native grounded values use. Numbers, booleans and short texts have no identity on either tier, so their confidence would be lost; and a copied value would lose it silently.
- **Reuse `Grounded<T>` with no sources.** What the interpreter does today. It makes "grounded" mean two things, and breaks the rule that a grounded value has a source.
- **Require the conversion to be written everywhere** (`answer.ignoring_confidence()` at every use). It would make every program that calls a prompt noisier to make a rare case explicit. Refused under the syntax law: the common case is the shortest. The conversion is written only where losing the confidence matters.

**The name.** `Uncertain<T>` says what a reader needs to know about the value, beside `Tainted<T>` and `Grounded<T>`, which say the same kind of thing. `Confident<T>` was rejected because a value at 0.2 is not confident; `Scored<T>` and `Rated<T>` do not say what the score is. This is shared grammar: the frontend session reviews it.

## Across the tiers

- **Backend:** a served response, a table write and an action's answer no longer fail on a value because a model was unsure of it. One layout on both tiers.
- **Frontend:** a route or an action that declares `Uncertain<T>` gives a screen the answer and how sure the model was, as typed JSON, so a form can show "the assistant is 62% sure" without a second call. A field declared plain is unchanged on the wire.
- **AI:** an assistant's tool call through a declared action is gated on the real confidence of what it passes, on the interpreter and in a compiled service alike, and the compiler refuses a program that loses that confidence before a gate. A person reading the timeline sees the confidence each step carried.

## Slices

- [x] **CV-1. Stop the breakage, interpreter only, no syntax.** Built 2026-12-06 (#291). A grounded wrapper with no sources is a confidence and nothing else: the strict JSON writer, equality and map keys, a table column and a built-in method the checker typed plain read the value inside it. Tests: the program above; equality and a map lookup across a split vote; a served response. This changes no semantics the design keeps, and it is removed by CV-3, when such a wrapper stops existing under a plain type.
- [x] **CV-2a. The type exists.** Built 2026-12-08. `Type::Uncertain` is in the checker's type model with an answer in every place that handles types: it is displayed, searched for and rewritten like the other wrappers, it is assignable to its value and never the reverse, and everywhere a wrapper is only passed through to the type inside (layout queries, the JSON plan, the model's schema, columns, the printed result) it passes through. The name cannot be written in source yet and nothing produces a value of the type, so no program changes. Proof: the type's own tests, and the 622 checker, JSON and prompt-format tests unchanged.
- [ ] **CV-2b. A prompt's answer is uncertain.** The rest of CV-2 as first written: the name in source, the call-site promotion for prompts, recorded conversion sites, lifting through operators, methods, fields, indexes, loops and patterns, `and`/`or`/`if`. Until CV-3 and CV-4 carry the confidence at run time, both tiers run an `Uncertain<T>` as its `T`, as they run a `Tainted<T>`. Programs that compile today still compile; a test walks the book's examples and the corpus.
  - As first written: **CV-2. `Uncertain<T>` in the checker.** The type, the call-site promotion for prompts, assignability to `T` with recorded conversion sites, lifting through operators, methods, fields, indexes, loops and patterns, `and`/`or`/`if`. Programs that compile today still compile; a test walks the book's examples and the corpus.
- [ ] **CV-3. The interpreter wraps where the type says.** The run-time carrier becomes its own thing, not a grounded value; the recorded conversion sites unwrap. `value.confidence()`.
- [ ] **CV-4. Native.** The grounded layout for `Uncertain<T>`, the model's reported confidence attached on both tiers, and the confidence gate read natively. A both-tier test of the triage program.
- [ ] **CV-5. The gate rule.** The compile error for a confidence lost on the way to a gated tool, and `ignoring_confidence()`.
- [ ] **CV-6. The JSON form,** after the frontend's review: `{"value", "confidence"}` in the public JSON mapping, the contract, the generated client and OpenAPI.
- [ ] **CV-7. `@min_confidence` over values at compile time,** the deferred second half of the confidence design: a declared floor the checker proves from the effects a value passed through.

## Not in scope

- Changing how a confidence is computed (the least of what went in; an ensemble's agreement).
- A stream's per-chunk confidence, which is already a separate carrier.
- Calibration, which records confidence against correctness and reads neither from values.

## Open questions for review

1. **The name** `Uncertain<T>`, and the two method names `confidence()` and `ignoring_confidence()`.
2. **The JSON form** `{"value": T, "confidence": Float}`, and whether a grounded value's form should gain `confidence` beside `sources`.
3. **Whether the gate rule (6) should also cover `approve`:** an approval shown a value could be shown its confidence.
