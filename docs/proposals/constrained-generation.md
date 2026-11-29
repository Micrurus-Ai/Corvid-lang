# Generation constrained to declared types

**Status:** proposed 2026-11-29; built, G1 to G4. No grammar.
**Owner:** AI (Mac session), launch track C, step 11.
**Roadmap:** "Generation constrained to declared types" in [backend-ai-roadmap](../backend-ai-roadmap.md); [generation](../ml-ecosystem.md#generation-and-prompt-programs). Builds on [native model inference](native-model-inference.md).

## The problem

A prompt that returns a type asks a model for JSON and decodes it:

```corvid
type Review:
    summary: String
    stars: Int
    tone: Tone

type Tone:
    | Warm
    | Neutral
    | Harsh

prompt judge(text: String) -> Review:
    route:
        _ -> local_chat
    "Judge this review: {text}"
```

A hosted model is asked through its provider's structured-output mode. If a reply does not decode, `with repair N` asks again, up to `N` times, each attempt costing money. A local model has no such mode. Today a prompt routed to one must return `String` (`E0244`), because free text that happens to look like JSON is not something to build on.

## The design

A local model can only produce a value of the declared type. At every step of generation, the model may only choose tokens that keep the answer a valid prefix of the type's JSON form. When the value is complete, the answer ends. So malformed output cannot happen; it is never generated and then repaired.

- **One definition, every tier.** The constraint is the prompt's output schema, the JSON Schema `corvid_public_json` builds from the declared type. That is the schema hosted providers already receive, so a hosted model and a local one are held to the same definition. Nothing is written twice.
- **The engine is `llguidance`,** the pure-Rust constrained-decoding library vLLM and others use. It compiles a JSON Schema to a grammar, and at each step computes the tokens allowed next, over the model's whole vocabulary, in well under a millisecond. Its token trie is built from the tokenizer Corvid already reads from the GGUF file.
- **Everything the schema says is enforced:**
  - records with their fields in declared order;
  - `Option` as `null`, lists and maps;
  - sum types (`oneOf` with `const` tags), including `Result<T, E>`;
  - the text-held scalars' patterns (`Decimal`, `Currency`, `Bytes`) and formats (`Instant` as `date-time`, `Duration`).

  A schema feature llguidance cannot enforce exactly is refused by name when the program is checked (`E0244`), never left unconstrained.
- **The model is told the shape too.** The prompt is followed by one line, "Answer with JSON of this shape:", and the schema, so the model's own probabilities agree with the constraint and the answer is better, not just valid.
- **Refinements stay checked.** A refined type (`Int where it >= 1 and it <= 5`) is constrained to its shape, an `Int`. Its predicate is checked when the value is decoded, as today, and a failure is a typed error or a `with repair` attempt. Constraining numeric ranges is a later step.
- **An answer that cannot finish fails loudly.** If the context fills before the value is complete, the call fails with `LocalModelFailed` ("the answer did not finish within the model's context"), never a truncated value.
- **Deterministic and replayable.** Greedy decoding under the constraint gives the same value for the same prompt on the same device. The trace records the value, and replay serves it.

`E0244` for a typed answer is lifted. A prompt routed to a local model may return any type whose schema can be enforced.

## Across the tiers

- **Backend:** a typed prompt runs on a local model with the same guarantee a typed function has: its result is a value of its type. There is no repair loop paying for a second attempt, because a malformed first attempt cannot happen.
- **Frontend:** a form or page that shows a prompt's result is generated from the same declared type, so it never meets a shape it cannot render.
- **AI:** an assistant acting through a declared action that calls a typed local prompt gets a typed value, with effects, budgets and replay unchanged.

## Alternatives considered

- **Corvid's own constraint engine.** It would remove a dependency, but a correct and fast one (an Earley parser over JSON Schema plus a token trie) is a second implementation of a solved problem. llguidance is pure Rust and widely used, and its failure modes are known. So it was not chosen.
- **Parse free text and repair.** That is what a model without constraints needs, and what `with repair` does for hosted models. It costs an attempt per failure, and a small local model fails often. It was refused for local models because a constraint makes the failure impossible.
- **A Corvid-specific grammar from the type, not JSON Schema.** It is more exact for refinements, but it would be a second description of each type beside the one hosted providers receive. It was refused under single source of truth. Ranges can extend the schema itself later.

## Steps

- [x] G1 (2026-11-29). The constraint: compile a prompt's output schema with llguidance, and refuse what cannot be enforced, by name. Tests use the schemas of every kind of Corvid type, accepting their valid JSON and rejecting near misses.
- [x] G2 (2026-11-29). Constrained generation on GGUF models: `GgufFile::generate` takes a constraint. The token trie is built from the file's tokenizer, and allowed tokens are masked at each step. A tiny random-weight model produces only valid values of a record, a sum type and a list, every time.
- [x] G3 (2026-11-29). The local adapter: a typed prompt routed to a local model is constrained, `E0244` for a typed answer is lifted, and the schema line is added to the prompt. Driver tests, trace and replay.
- [x] G4 (2026-11-29). Docs, tour, invention entry ("Malformed output cannot happen"), and the reference.

## Not in scope

- Constraining refinement predicates, such as numeric ranges or string lengths: decoded and checked as today.
- Hosted providers: they keep their own structured-output modes.
- Tool calls by local models: a later step.
