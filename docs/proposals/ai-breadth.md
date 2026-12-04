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

- [x] B1. Hosted `transcribe` on a model that `transcribes: true` (OpenAI), the same `Stream<Segment>` as local Whisper; traced by the audio's hash; replayed. Done 2026-11-30.
  - A model has only the methods it declares. `embed` needs `embeds: N` and `transcribe` needs `transcribes: true`; anything else is `E0243` naming what the model does have.
  - The transcript is recorded exactly as a local one is, `{"segments": [...], "end": ...}` under `scribe.transcribe` with the audio's SHA-256, so a replay serves either the same way. The identity is the provider and id hashed, as an embedding model's.
  - Segment times are the provider's (`verbose_json`, segment granularity). An answer without them is refused by name: a `Segment` with invented times would mislead a page that seeks to them.
  - The recording's format is read from its bytes and checked against the contract's `Upload<Audio>` list, `default_mime_for_format("Audio")`, called rather than copied. The provider is sent the matching file name.
  - A failed call is recorded too (`"end": "error"`), so a replay fails the same way.
  - Narrowed: OpenAI only; the whole answer arrives at once, because the endpoint with segment times does not stream; native builds refuse it by name. Filed to widen.
- [x] B2. `speak(text) -> Bytes` (OpenAI), the audio format declared on the model. Done 2026-11-30 (B2a).
  - `speaks: mp3 | wav | flac` names the capability and its format in one field, as `embeds: N` does; the formats are one list (`corvid_ast::SPEECH_FORMATS`) the checker and runtime read, each a format the contract's `Upload<Audio>` accepts, held so by a test.
  - `voice:` is required: the provider never picks one (no hidden defaults).
  - The audio is checked against the declared format before the program sees it.
  - The trace records the text and the audio, since a replay must give the same audio back; the identity hashes the voice and format with the model, since each changes what is heard.
  - A transcript's words may be spoken without `trusted`: speaking is not acting.
  - [ ] B2b. Serve audio to a page as audio, not base64 text: a route that returns speech answers with the declared media type, so a page plays it in an ordinary `<audio>` element (frontend's answer to review item 14). It changes what the contract and clients describe, so it needs a proposal and frontend review.
- [x] B3. `draw(prompt) -> Bytes` (OpenAI), the image format and size declared on the model. Done 2026-11-30.
  - `draws: png | jpeg | webp`, a required `size: "WxH"` and a required `quality:` (added 2026-12-01: left out, OpenAI's default quality decided the price, a hidden cost default), from the same `MediaFormat` list as speech, each format one an `Upload<Image>` accepts.
  - Speech and images share one path (`generate_media`): the trace, replay and the check that the answer is in the declared format, read from its bytes. Built first, as its own commit, so the second kind of media did not copy the first.
  - Unlike `speak`, `draw` refuses `Tainted` text without `trusted(...)`: a drawing prompt instructs a model.
  - A provider answering with a link instead of the image is refused: the program holds the image itself, and a replay can give it back.
- [x] B4. `rerank(query, items, fn (item) -> text)` with a local cross-encoder through `import model`. Done 2026-12-01. The owner chose the local model first: no reranking API exists at OpenAI, Anthropic or Gemini, and a hosted reranker is a new billed account.
  - The import is a cross-encoder folder (`config.json`, `tokenizer.json`, the ONNX model), told from a Whisper folder by its `...ForSequenceClassification` architecture; it runs through the existing `ModelFile` and tokenizer, with pair tokenization and inputs matched by name.
  - A function reads each item's text, so any typed record can be reranked, not only strings.
  - Search results (`Ranked`, `Grounded<Ranked>`) keep their type and sources with the new score; other items become `Ranked`. Grounded confidence is kept too.
  - Equal scores keep the items' order; only the passage is cut to the model's length, never the query.
  - [ ] B4b. Hosted rerankers (Cohere, Voyage, Jina), when the owner adds an account.
- [x] B5. Hybrid search on embedding columns. Done 2026-12-01 with no new syntax: a keyword `where` and `nearest` already compose as one query run by the database on both engines, and `rerank` (B4) reorders the result, so B5 is the proof (`a_keyword_condition_and_a_ranking_by_meaning_run_as_one_query`) and the documented pattern.
- [x] B6, done 2026-11-30 with B6a to B6c. `with provider_cache` (Anthropic, OpenAI).
  - [x] B6a. Every provider's prompt-cache reads and writes are recorded: `TokenUsage` and the usage ledger hold them, and the trace's `llm.usage` event carries them (OpenAI's `cached_tokens`, Anthropic's cache reads and writes, Gemini's `cachedContentTokenCount`). OpenAI and Gemini 2.5 cache long prompts on their own, so this is what was already happening, now visible. 2026-11-30.
  - [x] B6b. `with provider_cache`: the prompt's fixed text, its `system:` messages or the template before its first placeholder, is marked for Anthropic's cache (`CachePoint`); a prompt with no fixed text, or routed to a local model, is `E0248`. OpenAI and Gemini cache on their own, so their requests are unchanged. 2026-11-30.
  - [x] B6c. Cached prompt tokens at their own prices (2026-11-30). A cache write was priced as an ordinary prompt token, but Anthropic charges more for one (1.25 times the input price for its five-minute cache), so a budget under-counted a cached prompt's first call.
    - A model's price may add `cache_read_cost_per_million` and `cache_write_cost_per_million` beside `input_cost_per_million` and `output_cost_per_million` (model prices MP-1), in a `model` block and in `corvid.toml`. A cache price needs the model's other two.
    - Every reader prices a call through `Runtime::model_call_cost(model, usage)`, now with the cache counts: reads and writes at their own prices, the rest of the prompt at the input price, the answer at the output price (`CallPrices::cost`).
    - A read with no declared price is charged the input price, which can only over-count, because no provider charges more for a cache read.
    - A write has no default. `with provider_cache` on a prompt that can reach a model priced without `cache_write_cost_per_million` is `E0254`. A price only `corvid.toml` gives is checked the same way before the request is sent, so nothing is charged below what it may cost.
    - Considered: pricing writes at the input price, as before, which under-counts Anthropic's writes; and a fixed multiple of the input price, which is a guess about a provider's prices that can become wrong.
- [x] B7, done 2026-12-01 (batch requests BR-1 to BR-3). `with batch` on prompts called from durable agents.
- [x] B8. Docs, tour, invention entry. Done 2026-12-01 for B7 ("Overnight AI Work, Paid For Once") and 2026-12-03 for B1 to B6 ("Every Kind of Model, One Declaration": `corvid tour --topic every-kind-of-model`, the README row, the catalog entry and its proof row).

## Not in scope

- Realtime voice conversations: a later step, on top of `transcribe` and `speak`.
- Video generation.
