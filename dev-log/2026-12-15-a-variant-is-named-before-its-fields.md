### A model names a variant before it writes the variant's fields

**Why.** The starter board's composer asks a model for one `Step`: `Plan(goal)`, `Add(card)`, `Move(moves)` or `Say(text)`. With Claude it held 10 messages of 10. With OpenAI's models it answered `Add` to almost everything: `gpt-4o-mini` held 3 of 9 and `gpt-4o` 4 of 9, so a visitor with an OpenAI key saw "Added 1 card" when they asked for a plan or a move.

**The cause.** OpenAI holds a model to a schema while it writes, and has it write an object's properties in the order the schema lists them. Corvid's JSON objects keep keys in alphabetical order, so a variant was sent as `fields`, `tag`, `type`, `variant`. The model had to write a variant's contents before saying which variant it was writing. It began the contents of `Add`, and was then held to `Add`. A small live comparison outside Corvid, same question and schema with only the order changed, confirmed it: `gpt-4o-mini` chose the right variant for 2 messages of 5 with the contents first and 5 of 5 with the name first.

**What this change does.**
- `crates/corvid-runtime/src/llm/written_order.rs`: a request is written with every property that can hold only one value (a variant's `tag`, `type` and `variant`, a `Result`'s `tag`) ahead of the object's other properties. Only the order changes: the same keys and values are sent, and an answer is read as before.
- It is used wherever a request with a schema is sent as JSON: OpenAI, providers that speak OpenAI's API, OpenAI batches, Ollama and Gemini.

**Decisions.**
- The order is set where the request is written, not by turning on ordered JSON objects for the whole build. The workspace keeps alphabetical keys on purpose (traces, replay and generated files do not depend on how a value was built), and `vendor/llguidance` is patched to keep it so.
- The rule is general, "what can only be one value is written first", not a special case for variants: a `Result`'s `ok` or `err` had the same weakness.
- Nothing was renamed and the answer's shape is the same, so recorded answers, traces and replay are untouched.

**Using all three tiers.** The board's composer is the place a person's sentence becomes one of the same typed actions the buttons use. This fix is in the model layer only, and every tier above it gains: the same `Step` type now reads correctly from more than one provider, with no change to the program.

**Found while doing this, and not fixed here.**
1. "Plan the launch of a weekly newsletter" still fails on both OpenAI models (one adds a single card, one asks for details). The order is right now, so this is the prompt's wording. Changing the wording changes every recorded answer of the starter, so it is its own change.
2. A prompt shows a choice with no fields as `{"fields":[],"tag":"variant","type":"Column","variant":"Planned"}`, where `Planned` says the same. A board of six cards spends most of its prompt on this.
3. A record's fields are also written in alphabetical order, not the order declared. A program that declares `reasoning` before `answer` to have the model think first does not get that.
4. A local model (constrained by llguidance) takes the schema as a value, so this change does not reach it.

Items 2 to 4 go on the readiness list in the next list update, once the open changes to that file have merged (they all edit the same lines).

**Tested.** Three unit tests of the order (a variant as Corvid's own builders write it, a `Result`, and that nothing but order changes); the runtime's 73 model-layer tests. Live, with the fix, the real board held 7 of 9 on `gpt-4o-mini` (was 3) and 8 of 9 on `gpt-4o` (was 4).

**Not tested.** Ollama and Gemini with a live model: the order is applied there because they are sent the same schema, but whether they write in schema order was not checked. No test sends a request to a stand-in server and reads the bytes; the unit tests hold the writer the requests go through.
