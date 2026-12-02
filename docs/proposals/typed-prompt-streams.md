# Typed prompt streams that yield each item as it completes

**Status:** proposed 2026-11-30. No grammar changes. It changes what a typed stream prompt sends hosted providers and what a route streaming typed items delivers to a page, so it is posted to frontend development as item 16 of the [review brief](frontend-review-2026-11-27.md).
**Owner:** AI (Mac session). Roadmap: "A typed stream yields its whole answer as one value", in [backend-ai-roadmap](../backend-ai-roadmap.md).

## The problem

```corvid
type Issue:
    line: Int
    severity: Severity
    message: String

prompt review(code: String) -> Stream<Issue>:
    "List the problems in this code: {code}"

agent check(code: String) -> List<Issue>:
    found: List<Issue> = []
    for issue in review(code):
        found.append(issue)
    return found
```

`Stream<Issue>` says the answer is any number of issues, each usable as soon as it exists. Today it is neither:
- **Hosted models** are sent the schema of one `Issue`, and the stream yields that one value after the whole answer has arrived. Structured outputs fall back to one whole call in every adapter (46d's recorded non-scope).
- **Local models** do the same since 2026-11-29: one `Issue`, held to its shape.

So a program asking for a list of issues gets one, and a page showing them waits for all of them.

## The design

- **The model is asked for every item.** A `Stream<T>` prompt is sent the schema of `{"items": [T, ...]}`. An object at the top level is what every provider's structured-output mode accepts (OpenAI's strict JSON schema, Anthropic's tool input and Gemini's response schema all require one). The shape line a local model is shown says the same.
- **Each item is yielded when it is complete.** One incremental reader follows the answer's text as it streams and yields an item the moment its closing bracket arrives, decoded and held to `T` (refinements included) exactly as a whole answer is. The same reader serves both:
  - **Hosted models:** the provider's streamed text, now requested with `stream: true` for structured outputs too. Anthropic streams the tool input as `input_json_delta`, and OpenAI and Gemini stream the JSON text.
  - **Local models:** the tokens constrained generation writes. The constraint guarantees the text is always a valid start of the object, so every item it closes decodes.
- **Budgets and limits apply as items arrive:** `with max_tokens` and the cost of the tokens so far are checked as the text streams, as `Stream<String>` does today (46d). A limit reached mid-answer ends the stream with the typed failure after the items already yielded.
- **A malformed item fails the stream where it is, never silently:** the items before it have been delivered; the failure says which item and why. A hosted answer that does not finish its object fails the same way.
- **Traces and replay:** the trace records the answer's text and where its chunks ended, as `Stream<String>` does. Replay feeds the same text through the same reader, so it yields the same items at the same points. The existing resume token, which already lists the elements delivered, resumes after the last whole item.
- **Partial answers stay `Partial<T>`:** a field-by-field view of one value that is still being written is a separate type, unchanged here.

## What changes for existing programs

A `Stream<T>` prompt of a type other than `String` now yields zero or more items instead of exactly one. The type does not change, and a loop over the stream works as before. A program that used `Stream<T>` to mean one value, read once, should declare `-> T`; the migration note in the reference says so. In the repository, only the local-model test added on 2026-11-29 (`a_typed_stream_answers_values_of_its_type_and_replays`) relies on exactly one item, and TS-2 changes it to read every item. No example, tour or book chapter streams a typed prompt.

## Across the tiers

- **Backend:** one reader yields typed items from hosted and local models alike, with budgets checked as they arrive.
- **Frontend:** a route that streams `Stream<Issue>` sends each issue as it is complete, so a page lists the first issue while the model is still writing the rest, with the type the contract already describes. Nothing new to generate.
- **AI:** an assistant calling an action that streams typed items receives each as a typed value, through the declared action, with its budget.

## Alternatives considered

- **Ask for a JSON array at the top level.** One fewer level, but providers' strict structured-output modes refuse a non-object root, so hosted and local models would be asked for different shapes.
- **One provider request per item.** Each item would be its own call: slower and dearer, and the model loses the context of the items before.
- **JSON lines instead of an object.** Easier to split, but no provider's structured-output mode produces it, so hosted answers would be unconstrained text.

## Steps

- [x] TS-1. The incremental reader, with tests over every kind of item type and over text split at every character (`llm::stream_items`, 2026-11-30).
- [x] TS-2a (2026-12-02). Every typed stream, on every model and dispatch clause, is asked for `{"items": [...]}` through one `corvid_prompt_format::prompt_reply_schema` that the interpreter, the local-model context check and the contract's cost bound share, and yields every item in order, held to `T` by the path a whole typed answer takes (repair, grounding and citations included). An answer of another shape is refused by name. `Stream<Partial<T>>` keeps its snapshots of one value. The items arrive together when the answer ends.
- [x] TS-2b (2026-12-02). A local model hands on its text as it generates (`GgufFile::generate_streaming`, a character split across tokens held until whole), through the local adapter's `stream`, so `Stream<String>` streams from local models too. A typed stream reads that text through the TS-1 reader and yields each item when it closes, decoded and held to `T`, with token limits checked as it arrives and the cost on the last item. Only a prompt that needs nothing from the whole answer streams this way: one with a dispatch clause, repair, a strict citation, a judge, calibration, or anything grounded keeps the TS-2a path, because an item already delivered cannot be asked again. A failure after some items delivers every whole item first. The reader now refuses an object with no `items` list instead of reading none.
- [x] TS-3 (2026-12-02). OpenAI, Anthropic, Gemini and Ollama stream a typed stream's answer. One item relay (`llm::item_relay`) reads each provider's text with the shared reader and turns each item back from the provider's dialect as the whole answer path does: OpenAI's strict-mode tuples, and Anthropic's tool input through `input_json_delta`. It passes on `{"items": [...]}`, so traces, replay and the interpreter see what a whole answer gives. Other structured answers are still read whole. Found and fixed: Gemini's and Ollama's streams built their own request body without the sampling settings, and neither reported usage. Gemini's never ended with `done`, and Anthropic's reported no usage. Each now sends the request a whole call sends and reports its usage on the last chunk.
- [x] TS-4 (2026-12-02). `corvid tour --topic typed-item-streams`, the README row, the catalog entry "Typed Items As The Model Writes Them", its proof row, and the book's section with the migration note: a prompt that meant exactly one value returns `T`.

## Not in scope

- `Partial<T>` for a value that is still being written.
- Streaming items of nested lists (a `Stream<List<T>>` yields whole lists).
