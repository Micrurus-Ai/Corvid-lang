# AI breadth: every kind of model, one shape

**Status:** proposed 2026-11-29. No new grammar productions beyond review item 13's string value in a model field; posted as item 14 of the [review brief](frontend-review-2026-11-27.md) because the contract changes.
**Owner:** AI (Mac session), the v0.2.0 task "AI breadth" in [ROADMAP.md](../../ROADMAP.md#releases).
**Builds on:** [embeddings that know their model](embedding-types.md) (E1's `provider:` and `name:`), [native model inference](native-model-inference.md) (`transcribe`, `Segment`).

## The problem

An AI application uses more than chat: it transcribes a call, reads an answer aloud, draws an image, reranks search results, and sends a thousand prompts at once at half price. In Python or TypeScript each is a different SDK with its own client, its own retry and cost story, and no shared trace. In Corvid today only prompts and local models have a typed, traced, budgeted, replayable surface.

## The design

Every capability is a method on a declared model, typed by what the model does. The same call works on a hosted model and, where one exists, a local one, so moving between them changes the declaration, not the program.

```corvid
model scribe:
    provider: openai
    name: "gpt-4o-transcribe"
    transcribes: true

model narrator:
    provider: openai
    name: "gpt-4o-mini-tts"
    speaks: true

model painter:
    provider: openai
    name: "gpt-image-1"
    draws: true

model ranker:
    provider: cohere
    name: "rerank-v3.5"
    reranks: true

agent briefing(call: Upload<Audio>) -> Bytes:
    said: List<String> = []
    for segment in scribe.transcribe(call):
        said.append(trusted(segment.text))
    return narrator.speak(summarize(said))
```

- **One method per capability:** `transcribe(audio) -> Stream<Segment>` (the same `Segment` a local Whisper model streams), `speak(text) -> Bytes` (audio in the model's declared format), `draw(prompt) -> Bytes` (an image), `rerank(query, documents) -> List<Ranked>`. A model declares what it does (`transcribes: true`, ...); calling a method it does not declare is a compile error naming the model and what it declares.
- **What a model returns stays untrusted where it should:** a transcript's words are `Tainted`, as for local models; a reranked document keeps the provenance it came with.
- **Same as every model call:** effects and `@budget` from the model's declaration; each call traced (`llm_call`-shaped events named by method, with the input's hash in place of audio or image bytes); replay serves the recorded answer; differential replay runs it again.
- **Batch requests** are a prompt modifier, `with batch`, on a prompt called from a `durable` agent: calls are queued to the provider's batch API (about half the price, answered within hours) and the agent resumes when the batch completes. Its cost and latency are declared, so `@budget` and the agent graph see them.
- **Provider prompt caching** is declared on the prompt (`with provider_cache`), never turned on silently: it changes cost and what the provider retains, so it is the author's choice. The trace records cache reads and writes.
- **Hybrid search and reranking** build on embedding columns (E2, E3): `Passage.nearest(...)` combined with a keyword condition in one query, then `ranker.rerank(...)`.

## Across the tiers

- **Backend:** one declaration per model, every capability typed, costed and replayable; switching providers is a declaration change.
- **Frontend:** an `Upload<Audio>` field feeds `transcribe`; `speak` and `draw` return bytes a route serves with their media type, so a page plays or shows them without a client SDK.
- **AI:** an assistant uses each capability only through a declared action, with its budget; a transcript it receives is `Tainted`.

## Alternatives considered

- **A function per provider (`openai_tts(...)`).** Shortest to start, but every provider change edits every call site, and nothing is shared between local and hosted models.
- **Capabilities inferred from the model's name.** Less to write, but a renamed or new model would silently gain or lose methods; declaring them is four words and checkable.
- **Provider caching on by default.** Cheaper for most programs, but it changes cost and retention without the author choosing; refused under "no hidden defaults".

## Steps

- [ ] B1. Hosted `transcribe` on a model that `transcribes: true` (OpenAI), the same `Stream<Segment>` as local Whisper; traced by the audio's hash; replayed.
- [ ] B2. `speak(text) -> Bytes` (OpenAI), the audio format declared on the model.
- [ ] B3. `draw(prompt) -> Bytes` (OpenAI), the image format and size declared on the model.
- [ ] B4. `rerank(query, documents)` (Cohere and a local cross-encoder through `import model`).
- [ ] B5. Hybrid search on embedding columns (after E2 and E3).
- [ ] B6. `with provider_cache` (Anthropic, OpenAI).
  - [x] B6a. Every provider's prompt-cache reads and writes are recorded: `TokenUsage` and the usage ledger hold them, and the trace's `llm.usage` event carries them (OpenAI's `cached_tokens`, Anthropic's cache reads and writes, Gemini's `cachedContentTokenCount`). OpenAI and Gemini 2.5 cache long prompts on their own, so this is what was already happening, now visible. 2026-11-30.
  - [x] B6b. `with provider_cache`: the prompt's fixed text, its `system:` messages or the template before its first placeholder, is marked for Anthropic's cache (`CachePoint`); a prompt with no fixed text, or routed to a local model, is `E0248`. OpenAI and Gemini cache on their own, so their requests are unchanged. 2026-11-30.
  - [ ] B6c. The cost estimate prices cached prompt tokens at the provider's cached rate; today they are priced as ordinary prompt tokens.
    Design (2026-11-30): today a cache write is priced as an ordinary prompt token, but Anthropic charges more for one (1.25 times the input price for its five-minute cache), so a budget under-counts a cached prompt's first call. That is a safety gap for `@budget`, not only a better estimate.
    - A model declares its cached prices beside its input price, in a `model` block and in `corvid.toml`: `cost_per_cache_read_token` and `cost_per_cache_write_token`.
    - A call is priced as: cache reads at the read price, cache writes at the write price, the rest of its prompt at `cost_per_token_in`, and its answer at `cost_per_token_out`.
    - A cache read with no declared read price is priced at `cost_per_token_in`. That can only over-count, because no provider charges more for a read than for an ordinary token.
    - A cache write has no safe default, since a provider may charge more for one. So `with provider_cache` on a prompt routed to a declared model that names no `cost_per_cache_write_token` is a compile error naming the field. Writes happen only under `with provider_cache`, Anthropic's explicit cache point, so the static check covers every priced write. OpenAI and Gemini cache on their own and charge nothing to write.
    - Static cost analysis under `@budget` prices a `with provider_cache` prompt's worst case at the write price, since its first call writes.
- [ ] B7. `with batch` on prompts called from durable agents.
- [ ] B8. Docs, tour, invention entry.

## Not in scope

- Realtime voice conversations: a later step, on top of `transcribe` and `speak`.
- Video generation.
