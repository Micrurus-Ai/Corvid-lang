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
- [x] **CV-2b. A prompt's answer is uncertain.** Built 2026-12-08. A prompt declared `-> T` is called at `Uncertain<T>` (a grounded answer and a stream stay as declared), in the same file or imported. An operator, a built-in method, a field read, an index, a loop item and a pattern binding on an uncertain value give an uncertain result; `and`, `or`, `not`, `if`, `while`, `assert` and a `match` guard take an `Uncertain<Bool>`. Each place a value's type and its slot differ by the wrapper is recorded (`Checked.confidence_conversion_sites`) for CV-3 and CV-5. Until CV-3 and CV-4, lowering reads every `Uncertain<T>` as its `T`, in one place, so both tiers run as before. Proof: `tests/uncertain_answers.rs`; the checker, lowering and interpreter suites (956 tests) and the driver's unit tests (261); and `corvid check` over all 322 `.cor` files in the repository, where the only messages that changed are three deliberate rejections that now name `Uncertain<String>`.
  - **Changed from the design as first written: a plain `T` fits where an `Uncertain<T>` is held,** as a value the program is sure of. CV-2a had it refused ("nothing invents a confidence"). Without it, `label = classify(ticket)` followed by `label = "unknown"` stops compiling, and so does `[classify(a), "fixed"]`, which breaks rule 2. An untrusted value still does not fit. Beside a plain value an uncertain one joins as uncertain in either order, so two `match` arms or two list items do not drop a confidence by the order they are written in.
  - **Moved to CV-3: writing the name in source.** A route, action or record field that declared `Uncertain<T>` today would be served as its `T`, and change shape when CV-6 gives it `{"value", "confidence"}`. The name becomes writable when the run-time value exists and each boundary either carries it or refuses it by name.
  - Not lifted, on purpose: the result of a declared `fn`, `agent` or method (it says its own return type; the argument is converted and recorded), and the result of an `if` or `match` chosen by an uncertain condition.
- [x] **CV-3a. A program reads the confidence, and a method call keeps it.** Built 2026-12-08, interpreter only. `value.confidence() -> Float` on an `Uncertain<T>` or a `Grounded<T>`; on a plain value it is an unknown method. On the interpreter a built-in method's result now carries the least confidence its receiver and arguments carry with no source, as an operator's result already did; before, `classify(x).to_upper()` dropped it and passed a confidence gate that `classify(x)` did not. Native code refuses `confidence()` by name, so `corvid run` picks the interpreter. Proof: `corvid-vm/src/tests/uncertain_values.rs` (the triage program, the gate after a method, each kind of operation), the checker test, the native refusal test, and the spec's example compiled by the doc harness.
  - **Tried and withdrawn: giving both tiers the type.** With the lowering step removed, 11 of 479 native parity tests failed three different ways (an operator refused on `Uncertain<String>`, a destructor defined twice, a wrong result). Native code is not a pass-through for the type, so lowering keeps reading `Uncertain<T>` as `T`, and the interpreter stays the dynamic carrier it was. Lowering resolves a builtin method against the checker's own type, since `confidence()` exists on the wrapper only.
- [x] **CV-3b. The name is written in a signature.** Built 2026-12-08. `Uncertain<T>` is written in the parameters and the return type of a `fn` or an `agent`, and on a local, so a helper keeps a confidence across a call and reads it (`fn how_sure(label: Uncertain<String>) -> Float`). A plain value fits such a parameter, at confidence 1.0. Everywhere a value crosses JSON it is refused by name, `E0263`: a record or variant field, a tool, a prompt, a route, a table, a store, a connector operation, a fixture and a mock. Nesting is refused too: around `Grounded<T>` or itself, or inside `Grounded<...>`. The refusal rides on the one sweep that enumerates every signature position for lowering, so a new position cannot be added without deciding. Proof: three checker tests and an interpreter test of a helper reading its parameter's confidence.
  - Not narrowed here, and stated: `Tainted<T>` is not a name a program can write at all, so `Tainted<Uncertain<T>>` exists only as an inferred type. A native binary runs an `Uncertain<T>` parameter as its `T`, as it runs every uncertain value until CV-4.
- [x] **CV-3c with CV-5. A confidence stops where the type says, and losing one before a gate is a compile error.** Built 2026-12-09 as scoped below, with three things settled while building. (1) The run-time mark is the existing `UnwrapGrounded` node around a value whose IR type is plain, not a new builtin kind: native code already runs that as the value itself, so no native file changed. (2) The compile error (`E0264`) applies to a whole file in which any agent reaches a confidence-gated effect, not only inside that agent: a helper that returns the answer as a plain value is where it is laundered, and the helper reaches no gate itself. (3) A condition (`if`, `while`, `and`/`or`, a `match` guard) ends a confidence without being an error, since nothing goes on from it as a plain value; without this nearly every branch on a model's answer would need `ignoring_confidence()`. Not covered, and stated: a conversion inside a list or an option (`List<Uncertain<T>>` to `List<T>`) is neither stripped nor refused; a `Grounded<T>` read as `T` still carries its confidence on the interpreter; and a module that returns a plain value has declared it sure, so the rule does not look into imported modules.
  - **Today.** The interpreter carries a confidence on a value whose type is plain: `helper(label)` with `fn helper(x: String)` hands `x` the answer's confidence, and a gate inside `helper` reads it. That is more than the type says, and native code cannot do it (a plain `String` has nowhere to keep one), so the two tiers disagree about whether the gate asks a person.
  - **The run-time rule.** At each recorded conversion from `Uncertain<T>` to a plain slot, the value is the plain value: the confidence ends there. Lowering marks those sites with a builtin kind (`PlainValue`), which the interpreter runs by dropping a confidence that has no source and native code runs as the value it already is. An argument to a tool or a prompt is not such a site: the gate and the prompt's effect read the argument's confidence before the callee takes the plain value.
  - **Why CV-5 has to ship in the same slice.** With the run-time rule alone, `helper(label)` then `page_on_call(x)` inside `helper` would stop asking a person, silently: a gate skipped by passing the value through a plain parameter. So the same slice makes that a compile error: in an agent or `fn` from which a confidence-gated tool can be reached, converting an `Uncertain<T>` to a plain `T` is refused, naming the tool, unless written `value.ignoring_confidence()`. Reaching a gated tool is read across modules, by the effect analysis the approval rules already use.
  - **What stays a narrowing.** The carrier is still a grounded value with no source inside the interpreter; giving it its own run-time type is internal and can follow. Native code still attaches only the prompt's declared confidence (CV-4).
  - **What breaks, on purpose.** A program that passes a model's answer through a plain parameter and then to a gated tool stops compiling, with the fix in the message: declare the parameter `Uncertain<T>`, or write `ignoring_confidence()`. The release notes say so.
  - Alternatives considered: *keep the dynamic carrier and teach native code the same* (impossible for plain numbers and booleans, which is why the design put confidence in types); *strip at conversion sites without the compile error* (the silent bypass above); *two lowerings, one per tier* (every consumer of the one IR would have to choose, and the tiers would differ by construction).
- [ ] **CV-4. Native.** The lowering step that reads `Uncertain<T>` as `T` is removed (the 11 parity failures of 2026-12-08 are the list of what native code must learn first). Probed again on 2026-12-09 with the step off: 14 of the 40 native prompt, retry and budget tests fail, in three kinds: an operator on an `Uncertain<String>` is refused, a destructor is defined twice for a type that differs only by the wrapper (`corvid_destroy_Result_String_String`), and the rest fail when run with no compile error. Each kind is its own slice. The grounded layout for `Uncertain<T>`, the model's reported confidence attached on both tiers, and the confidence gate read natively. A both-tier test of the triage program.
- [ ] **CV-6. The JSON form.** CV-6a built 2026-12-09 as scoped below; CV-6b is open. Settled while building: the encoder asks a value for its confidence through one hook with a default of 1.0, and the decoder hands the confidence to one hook whose default keeps the value, so only the interpreter's reader and builder changed; and `Uncertain<T>` stays refused in a route's parameters and body. Scoped 2026-12-09. The form was decided on 2026-12-08 (frontend review item 1): `{"value": T, "confidence": 0.62}`, the shape a grounded value has with `sources` in place of `confidence`.
  - **In a realistic program.**
    ```corvid
    type Triage:
        ticket: String
        priority: Uncertain<String>

    server desk:
        route GET "/triage/{id}" -> json Triage:
            return Triage(ticket_text(id), classify(ticket_text(id)))
    ```
    The page gets `{"ticket": "...", "priority": {"value": "urgent", "confidence": 0.62}}` and can show "62% sure" with no second call.
  - **CV-6a, the first slice: a record field and a route's response.** `Uncertain<T>` is written in a record or variant field and as a route's response type; `E0263` stays everywhere else. Lowering keeps the wrapper on those declared types (it still reads an expression's `Uncertain<T>` as `T`), so the one encoder both tiers share sees it and writes the form, asking the value for its confidence through one new hook beside the one that asks a grounded value for its sources. `to_json()` on such a record writes the same form. Reading: `{"value", "confidence"}` decodes to the value at that confidence; a bare `T` is refused with the expected shape, as a plain value is where `Grounded` is expected.
  - **Native code refuses by name.** A program that declares `Uncertain<T>` in a record field or a route cannot build natively until CV-4: a compiled value has no confidence to write, and writing `1.0` would be a wrong answer, not a narrowing. `corvid run` and `corvid serve` use the interpreter for it.
  - **Every tier from the one declaration.** The application contract, OpenAPI and the TypeScript client describe the field as the object with a `value` of the field's type and a `confidence` number. The Python, Kotlin and Swift SDKs read the object and keep the value, as they do for a grounded field, until each has a typed pair (filed with the slice).
  - **CV-6b-1, an action's result.** Built 2026-12-09. An action declared `-> Uncertain<T>` answers `{"value", "confidence"}` wherever its result is written: the served reply, a durable run's result, the assistant endpoint and `corvid act`. Lowering keeps the wrapper on an action's result type, the one type all of those read. Before this the contract and the TypeScript caller described the pair and the server sent the bare value. An agent that is not an action is still read as its `T`, so it keeps compiling natively; an action answering `Uncertain<T>` is refused natively by name. *Considered: a flag on the action beside an erased type*: two facts that can disagree.
  - **CV-6b-2, an action's input and a route's body.** Built 2026-12-09. Both are read from `{"value", "confidence"}` by the one decoder; a bare value is a 400 naming the shape. Lowering keeps the wrapper on an action's parameters and a route's body type. A route's path and query stay `E0263` as the design: a URL is text with no place for a confidence, and the message says to take it in the body. A form field and a command-line flag cannot carry one either, and say to send JSON. The confidence a caller sends has the caller's authority, no more: `requires` decides who may send it. Native refuses by name.
  - **CV-6b, still open:** a table column, a tool's and a prompt's signature.
  - Alternatives: *a sibling field* (`priority_confidence`): two fields that can disagree, and every reader must know the naming rule. *Always the object, even where plain is declared*: breaks every existing client. *A header or a side map of confidences*: the value and its confidence travel apart, which is the bug this proposal started from.
- [ ] **CV-7. `@min_confidence` over values at compile time,** the deferred second half of the confidence design: a declared floor the checker proves from the effects a value passed through.

## Not in scope

- Changing how a confidence is computed (the least of what went in; an ensemble's agreement).
- A stream's per-chunk confidence, which is already a separate carrier.
- Calibration, which records confidence against correctness and reads neither from values.

## Open questions for review

1. **The name** `Uncertain<T>`, and the two method names `confidence()` and `ignoring_confidence()`.
2. **The JSON form** `{"value": T, "confidence": Float}`, and whether a grounded value's form should gain `confidence` beside `sources`.
3. **Whether the gate rule (6) should also cover `approve`:** an approval shown a value could be shown its confidence.
