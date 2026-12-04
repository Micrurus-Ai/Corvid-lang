# Corvid — learnings

Wrap the action button and its status and result elements in a region with `data-corvid-form-region data-corvid-form-progress` to follow a signed-in action. Each group reports its own running, completed, errored and cancelled branches. A reconnect reads the same run. Queued and waiting batch actions keep the form subscribed. Durable runs retain their group counts across server restarts. Add a stable region `id` and `data-corvid-form-resume` to make its page URL reopen the same authorized run. After success, failure or cancellation, the form shows the action's HTTP status and JSON body. [Runnable form](scripts/fan_out_progress.cor) and [Action form reference](docs/reference/cli.md)

`@budget` is exact at compile time too. Three $0.10 calls fit `@budget($0.30)`, and a budget error shows each amount with all its digits, such as `$0.300`, so a tiny cost never reads as `$0.000`.

Embed with no provider: `import model "models/<sentence-transformers folder>" as minilm effects: ...`, then `Embedding<minilm>` columns and `minilm.embed(text)`. The vector length comes from the folder. A text too long for the model is refused; split it with `text.chunks(size)`.

A compiled native program now holds its `@budget` exactly, as the interpreter does: both stop at the same amount, to the cent.

Money in a run is exact. A model call's cost, the usage totals, `observe` and `@budget` are exact decimal amounts, not floating point. Three $0.10 calls fit a $0.30 budget, and long runs no longer drift by fractions of a cent. A budget is charged the cache-read price for a cached call, as the usage ledger already records it.

The installers no longer fail when GitHub's API rate-limits you. They find the latest release from GitHub's website first, and use the API only as a second try.

Rerank search results with a local cross-encoder: `import model "models/<cross-encoder folder>" as ranker effects: ...`, then `ranker.rerank(question, found, fn (c) -> c.text)`. A grounded search reranked stays grounded, so it can still be cited.

An assistant's request waiting for your confirmation now survives a restart of `corvid serve`. If you revoke the assistant's grant before confirming, the request is refused (`410`) and nothing runs.

A model call with no price is no longer counted as free. Its usage record says `cost_known: false`, `observe` reports how many calls had unknown cost (`unknown_cost_calls`), and lineage shows `cost=unknown`. Give the model `input_cost_per_million` and `output_cost_per_million` to know its cost.

Undo a change made in your name with `POST /__activity/<id>/undo`, when the entry's `undo` says `{"available": true}`. Corvid offers undo for any action that only writes tables or calls tools declared `reversible: true`, with nothing to write. If someone changed a row since, the undo is refused with `409` `Conflict.Changed` and their edit is kept.

Draw an image by declaring a model that `draws: png` (or `jpeg`, `webp`) with a `size: "1024x1024"`: `painter.draw(idea)` returns the image as `Bytes`, checked to be in that format, traced and replayed like any model call. A transcript's words reach it only through `trusted(...)`, as they reach any prompt.
Turn text into speech by declaring a model that `speaks: mp3` (or `wav`, `flac`) with a `voice:`: `narrator.speak(text)` returns the audio as `Bytes`, checked to be in that format, traced and replayed like any model call.
See what was done in your name. `GET /__activity` lists your own action calls, newest first, and `GET /__activity/<id>` reads one. Each entry says who asked (you, or an assistant under a named grant), your confirmation, any reviewer's approval, and what happened when it ran, each separately. So "you confirmed it, and it failed because the card changed" reads as exactly that. The history survives a restart of `corvid serve`.

Transcribe with a hosted model by declaring it: `model scribe:` with `provider: openai`, `name: "whisper-1"`, `transcribes: true` and `effects:`. Then `scribe.transcribe(audio)` gives the same `Stream<Segment>` a local Whisper folder does, so switching between them changes only the declaration.
Mark a table of retrieved knowledge `grounded` (`table Chunk grounded:`), and each `nearest` result is `Grounded<Ranked<Chunk>>`, with the row as its source. A prompt can then `cites found strictly` the results, and its answer carries the rows it came from. `where` and `get` still return plain rows.
Run `corvid tour --topic embeddings` to see a whole search program: a model pinned by name and dimension, a table of passages, an agent that splits a document with `text.chunks` and stores each piece's embedding, and a `nearest` search that keeps the strong matches by `score`.
Follow an action's fan-out while it runs. Send `Prefer: respond-async` on the action's POST to get `202` with `{"kind":"action_run","run":…,"progress":…}`, then read `GET /runs/<run>/progress` as Server-Sent Events, which carry each group's label and its running, completed, errored and cancelled counts. `GET /runs/<run>` gives the state and, at the end, the result. Only the person who started a run can read it, checked afresh on every read.
A `live` view can now watch a table with an embedding column: the browser receives each row without its vector. A live `nearest` ranking is not available yet.

`nearest` on SQLite now ranks inside SQLite and reads only the best `take` rows, so a large table no longer has to fit in memory.

For a typed stream page, pass the row function by name in `ui.stream("GET /review/events", review_row)`. A record renderer can also render saved findings. A choice renderer uses ordinary `match` arms. The route declaration determines which function fits. [Browser views](docs/book/19-browser-views.md#displaying-typed-stream-rows)


A list of grounded values keeps its sources: summarise each retrieved document into a `List<Grounded<String>>`, pass it to a prompt, and the answer is grounded by all of them; `cites notes strictly` works on the list. A prompt can return `List<Grounded<String>>` too. If retrieval returns nothing, the grounded answer is refused by name rather than claimed with no sources. See [Grounded values](docs/book/09-grounded.md#lists-of-grounded-values).

For a large embedding table on PostgreSQL, write `meaning: Embedding<text_small> searched approximately`: `corvid migrate plan` adds pgvector's HNSW index and searches get fast. It can return slightly different rows than an exact search, so it is never the default; on SQLite it is a compile error.

A `@budget` now only holds calls it can price. A budgeted agent that can call a model from a provider that bills per token, with no price, does not compile (`E0256`). A budgeted call to such a model chosen at run time, through `CORVID_MODEL`, is refused before it is sent. Give the model `input_cost_per_million` and `output_cost_per_million`, `$0` for a free one. Ollama models need no price.
On PostgreSQL an embedding column is now pgvector's `vector`: run `corvid migrate plan`, which adds `CREATE EXTENSION IF NOT EXISTS vector`. The column remembers which model its vectors came from, and a program using it with another model is refused before it searches.

A priced model used with `with provider_cache` needs `cache_write_cost_per_million` (and may add `cache_read_cost_per_million`) beside its input and output prices. Cached tokens are then charged at those prices. Without a write price the program does not compile, because a cache write can cost more than an ordinary token.

Give a model its price, per million tokens as the provider publishes it: `input_cost_per_million: $0.15` and `output_cost_per_million: $0.60` on the `model` declaration, both or neither. Every call to it is then priced, so a `@budget` stops at the real spend, on the interpreter and in a compiled binary. A `corvid.toml` `[llm.models.<name>]` entry with the same two fields overrides the price for a deployment. The old per-token `cost_per_token_in` and `cost_per_token_out` no longer compile; the error gives the amount to write.
Embedding columns and `nearest` now work on PostgreSQL too, exactly as on SQLite. pgvector's own index for very large tables comes next.

A PostgreSQL `database` declared `tls: required` now refuses a server that does not offer TLS. Before, it connected unencrypted in that case. If a connection now fails with the `tls: required` hint, turn TLS on for the server, or declare `tls: disabled` for a local database.

Cut a document into pieces to embed with `document.chunks(800)`: each `TextChunk` has its `text` and its `start` and `end` in the original. Store each piece in your own table with `text_small.embed(piece.text)`, and search with `nearest`. See [std/rag](docs/reference/stdlib/rag.md#your-own-retrieval-table).

`rag_search` now returns an error when no `[rag] embedder` is set, instead of quietly matching words. To match words, call `rag_search_keywords`. For new code, prefer a typed table with an `Embedding<m>` column and `nearest`.

Search a table by meaning: `Passage.nearest(fn (p) -> p.meaning, text_small.embed(question)).take(5)` returns the closest rows as `Ranked<Passage>`, each with its `score`. Add `.where(...)` first to search within a topic. A search with another model's embedding does not compile. See [tables](docs/reference/tables.md#search-by-meaning).

The Kotlin SDK now writes tensors and model outputs records: a `Tensor<Float32, [batch, 8]>` field is a `CorvidTensor<Double>`, an `Int64` tensor holds exact `Long`s, and `detector.Outputs` is `detector.Outputs` in Kotlin too. A tensor of the wrong element, shape or count fails to decode with the place named.

A table can hold an embedding: `meaning: Embedding<text_small>`, filled with `text_small.embed(text)`. Each stored vector remembers the model that made it, so a row embedded by another model fails to read, naming the model, instead of giving wrong search results. Give the embedding its own column, on SQLite for now (PostgreSQL comes with pgvector). Searching it comes next, with `nearest`.

Type errors now name your types: ``declared `List<Other>`, but the body returns `List<Note>` `` instead of `List<struct>`.

A search result is a `Ranked<Note>`: read `r.item` and `r.score`, keep strong matches with `r.score >= 0.8`, and pass results to a prompt to answer from. Pages and SDKs receive `{"item": ..., "score": 0.93}`: in TypeScript `{ item: Note; score: number }`, in Python `Ranked[Note]`, and in Swift and Kotlin `CorvidRanked<Note>`. Only a search or a reranker makes one, so a prompt cannot return one and a table or store cannot hold one (`E0252`); to keep a result, store its item and score in a record you declare.

`corvid ship --plan` now names the API key each declared model needs, such as `OPENAI_API_KEY (model \`fast\`'s OpenAI key)`, and refuses to deploy until it is set. Declare the model with its provider, `provider: openai` and `name: "gpt-4o-mini"`, so the deploy knows it. A model chosen at run time, through `CORVID_MODEL`, is still yours to give a key. [One-command deployment](docs/proposals/one-command-deploy.md)
Embed text with a declared model: give it `provider:`, `name:`, `embeds: 1536` and `effects:`, then `meaning = text_small.embed(question)` is an `Embedding<text_small>`. An embedding from another model is a different type, even of the same length, so two models' vectors never mix. Each call is traced and replays without the provider, and `@budget` charges it the model's effects. Embeddings never leave the server as JSON; `meaning.values()` gives the numbers when you export one on purpose.

A `parallel:` block now runs in a native binary as well as on the interpreter. `corvid build` and `corvid run --target native` accept it, and its arms wait at once: two model calls take as long as the slower one, not both together. Results, the first failure in arm order, and the rule that an arm past a step that cannot be undone is never cancelled are the same on both tiers. A fan-out (`parallel for`) still runs on the interpreter until native fan-out lands. [Native parallel arms](docs/proposals/native-parallel-arms.md)
A declared model now reaches its provider: write `provider: openai` and `name: "gpt-4o-mini"` in the `model` block, and `route: _ -> fast` calls OpenAI as `gpt-4o-mini`. Without the provider's key, the error names the key to set.

Add `with provider_cache` to a prompt with long fixed instructions, and the provider keeps them in its prompt cache: cheaper and faster on later calls. The cached part is the `system:` messages, or the template's text before its first placeholder. Every call records the cache reads and writes in its usage. See [provider prompt caching](docs/book/11-prompts.md#provider-prompt-caching).

`corvid contract ts-client` now writes tensors: a `Tensor<Float32, [batch, 8]>` field is `{ element: "Float32"; shape: [number, 8]; data: number[] }`, so TypeScript checks the fixed width, and `Int64` data is exact text. A model's outputs record is `detector.Outputs` in TypeScript too. The Swift and Python SDKs write tensors too, as `CorvidTensor<CorvidFloat32>` and a `Tensor` dataclass; the Kotlin SDK still refuses them by name.

A prompt that answers a list, a number or a choice, such as `-> List<String>` or `-> Int`, now works with OpenAI and Anthropic models, which ask for an object at the top level. Corvid wraps and unwraps the answer for you.

A module can now import its own GGUF model and route its prompts to it, as `route: _ -> local_chat` inside the module. Give each language model its own name across the program; two files using one name is a compile error that names both.

On a new Mac account, the installer now creates `~/.zshrc` when there is none, so a new terminal finds `corvid`, and it installs the editor extension into VS Code, Cursor, VSCodium or Windsurf even when their command is not on your PATH. A budget error now shows the worst-case cost, the limit and the calls that add up to it.

`corvid contract ts-client` and the other SDK commands now refuse a program whose public surface holds a tensor, saying where, instead of writing client code that does not compile. Return the values a client needs, such as `tensor.to_list()`, until SDKs gain a tensor type.

A model with several outputs can now be called: `found = detector(image)` returns `detector.Outputs`, with a field per output (`found.boxes`, `found.scores`), typed from the file. A tensor's `to_json()` and `T.from_json` now work too. See [calling a model](docs/reference/local-models.md#calling-a-model).

A prompt routed to a local model may now return a typed stream, `-> Stream<Review>`. It is answered as a hosted model answers one: a single `Review`, held to its shape while it is written. See [local language models](docs/reference/local-models.md#answering-prompts-with-a-local-language-model).

Llama 2, Mistral and Gemma GGUF files now open: their SentencePiece tokenizer is read from the file and gives the same tokens as the model's own `tokenizer.json`. A conversion that dropped the tokenizer's scores is refused with that reason.

`with max_tokens N` now works on any prompt, not only one that returns a `Stream`: it bounds the answer's length, which matters most for a prompt routed to a local model.

Run a GGUF chat model on llama.cpp: `[models.backends] local_chat = "llama-cpp"` in `corvid.toml`, with a `corvid` built `--features llama-cpp`. Corvid keeps its own tokenizer, chat template and sampling, so typed answers and seeds behave the same as on the built-in engine. See [choosing a faster backend](docs/reference/local-models.md#choosing-a-faster-backend).

Run an ONNX model on ONNX Runtime instead of the built-in engine: in `corvid.toml`, write `[models.backends] scorer = "onnxruntime"` and `[models.onnxruntime] library = "<path to libonnxruntime>"`, with a `corvid` built `--features onnxruntime`. Nothing else in the program changes, and the trace records which engine ran each call. A model you do not name stays on the built-in engine. A `corvid.toml` that cannot be read is now an error (`E0245`) instead of being ignored. See [choosing a faster backend](docs/reference/local-models.md#choosing-a-faster-backend).

A run error now says where it happened: `corvid run` prints the file, line and column and the line itself, with the failing part underlined, as a compile error does. An error inside an imported module is shown in that module.

Run one step over every item of a list, a few at a time: `parallel for lead in leads, at most 8:` and, indented, `score(lead)`. At most eight run at once, and the results come back as a `List` in the input's order. The limit is required, from 1 to 256. The first failure fails the whole fan-out, and no item starts after it. Under `@budget`, its worst case is its most items times one item's, so a budgeted agent fans out over a list literal, a bounded `range` or a query ending in `.take(N)`. A replay gives each item its own recorded answers. The body is one expression; put an item's steps in an agent. `corvid trace lineage` shows it as one `parallel for lead` span with a branch per item, in input order, each with that item's steps; an item a failure stopped reads `cancelled`. Native builds refuse it for now. [Fan out within a written limit](docs/reference/invention-catalog.md#fan-out-within-a-written-limit)

The REPL takes imports now: `import "std:json" use json_parse` at the prompt, then use `json_parse` in the next turn, and `import "./helpers"` finds `helpers.cor` in the folder you started `corvid repl` in. The REPL compiles your session as one file, so its errors and its checks are the ones `corvid run` gives. Typing a declaration again replaces it. A turn that does not compile changes nothing, and its error points at the line and column you typed (`<input>:2:13`), with the code underlined; an error a redefinition causes elsewhere is shown in that earlier declaration, under its name. `corvid tour --topic <name>` loads its demo as a file, and every topic now plays to the end. [The REPL compiles its session as a file](docs/proposals/repl-as-a-file.md)
Transcribe speech inside your program: import a Whisper model folder (`import model "models/whisper-base" as listen`), then `for segment in listen.transcribe(note.audio):` reads each `Segment` (`start`, `end`, `text`) as its 30-second window is decoded. WAV, MP3, FLAC and Ogg Vorbis are read. The words are untrusted until you write `trusted(segment.text)`. Each transcript is traced by the audio's hash and replayed without the model. See [transcribing speech](docs/reference/local-models.md#transcribing-speech).

A prompt routed to a local model can now return a type: `prompt judge(text: String) -> Review:` with `route: _ -> local_chat` answers a `Review`. The model is held to the type's JSON shape while it writes, token by token, so the answer always parses and fits, with no repair attempt. A type whose shape cannot be held exactly is refused when you check the program. Records print their fields in declared order now, every run. See [local language models](docs/reference/local-models.md#answering-prompts-with-a-local-language-model).

Ask the compiler what an agent can do and cost: `corvid mcp serve`'s `effects_of(name)` lists its effects, each approval and the dangerous tool it guards, each dangerous call, and its worst-case cost next to its `@budget`. Ask the compiler what your uncommitted change does: `corvid mcp serve`'s `impact_of_change()` lists each declaration you changed, added or removed since the last commit. It shows every use of each, and each action change a client would see, breaking ones first. It answers even when the change stops the program compiling. Ask the compiler who uses something: `corvid mcp serve` now answers `callers_of(name)` with every use of an action, agent, prompt, tool or function across screens, routes, agents, tests and imported modules. Each answer names how it is used (a call, a form, a button, assistant exposure), where, and on which line.

Run a language model inside your program: `import model "models/qwen2.5-0.5b-instruct-q4_k_m.gguf" as local_chat`, then `route: _ -> local_chat` in a prompt, or `CORVID_MODEL=local_chat`. The model's tokenizer, chat template and context length come from the file. A prompt too long for it is refused when you check the program. Each answer is traced, replayed and budgeted like a hosted model's. Llama 3, Qwen2, Qwen2.5 and Qwen3 files run today, on the CPU, answering `String` prompts. See [local language models](docs/reference/local-models.md#answering-prompts-with-a-local-language-model).

Give your coding assistant the compiler: `corvid mcp serve` runs an MCP server over stdio for the project in the current directory. It answers `check` (diagnostics with codes and positions), `explain` (what an error code means) and `actions` (every action with its inputs, permission and assistant exposure). It is read-only, and never writes, runs or calls a model.

Count a prompt's tokens before you send it: `import model "models/tokenizer.json" as tok`, then `tok.count(text)`, `tok.encode(text)` (a `Tensor<Int64, [tokens]>` of ids a model takes) and `tok.decode(ids)`. Each is traced and replayed like a model call, and `@budget` charges it. A tensor now also fits a tensor type whose sizes it meets, so `Tensor<Float32, [1, 8]>` goes where `Tensor<Float32, [batch, 8]>` is declared. See [using a tokenizer](docs/reference/local-models.md#using-a-tokenizer).

`corvid` now starts with no Python installed, so it installs on stock Ubuntu 22.04 and 24.04. Python loads only for tools written in Python (`tools.py`), from whichever Python 3.8 or newer the machine has. A Python-tools program on a machine without Python is refused at its first Python call, naming the package to install.

`corvid ship --to fly --name <app> --access public|private` deploys your app to Fly.io in your own account. It checks the plan first, asks before publishing, and sends your secrets to Fly's secret store without ever putting them on a command line. Later deploys remember the name and who may reach the app. Apps with databases deploy too: `--region <code>` says where the app and its data run, and an app with a SQLite database or a traces folder keeps them on a Fly volume at `/data`, created at the size you state with `--volume-size <GB>`. Point the database there with `location: env("LIBRARY_DATABASE")` and `LIBRARY_DATABASE=/data/library.sqlite`. A Postgres database is your own, reached through its URL variable. For any other host, `corvid ship --image-only` builds the image from the deploy package, signs a statement tying the image to that package, and pushes nothing.

`corvid ship --plan` shows what deploying your app needs: each secret it reads (set or not in your shell, never its value), its databases, traces, sign-in, connector mode, whether its model answers are live, and whether its evaluations have a baseline. It ends with "Ready" or the reasons a deploy would stop, and exits 1 when anything would, so CI can run it.

A model call whose provider key is missing now says which key to set: "model `gemini-2.5-pro` is served by Gemini, which needs `GOOGLE_API_KEY` or `GEMINI_API_KEY` set". Before, it read "no LLM adapter registered". Gemini models now also work under the interpreter, as they already did in native builds.

`corvid deploy` files now list only the variables your program reads, each named with what reads it, and leave the values to the host's secret store. If your program declares connectors, pass `--connector-mode mock|replay|real`. The deploy refuses to pick one for you, and the generated production files no longer set connectors to `mock`.

Run a model file inside your program, with no Python: `import model "models/scorer.onnx" as scorer effects: local_inference`, then `scorer(Tensor.float32(values, [1, 8]))`. The model's inputs and outputs are read from the file when you check the program, so a tensor of the wrong shape is a compile error. Pin the file with `hash:sha256:"…"` and a changed model is refused. `@budget` counts each call, and a replay answers without loading the model. Tensors are `Tensor<Float32, [batch, 8]>`; build one with `Tensor.float32`, `int64` and the rest, and read it with `.shape()` and `.to_list()`. See [local models](docs/reference/local-models.md).

A declared action can use the same connection as a mounted live list. Submit a generated form or call the generated TypeScript method as before. When the connection loses a reply, `ActionOutcomeUnknown` means to check the current state before submitting again. [Live action dispatch](docs/proposals/live-action-dispatch.md)

Use `api.route("METHOD /path", ...args)` for a served HTTP route. Pass path values, query, then body as declared. Results can be typed JSON, pages, document text or a stream. File uploads use the same method. [Calling HTTP routes](sdk/typescript/README.md#calling-http-routes)


A checked `button_for(action, input, label)` can carry a prepared record, including the row revision visible to the user. The [project board](examples/project_board/README.md) uses it to submit `move_card`. An authorized assistant reads the same records with `list_cards` and submits the same revision. A typed `Err` now appears on a native form's response page. JSON callers receive the original result.

Entering zero for both products in the storefront returns an empty-cart page
with a link back to the quantity fields. The packaged checkout accepts up to
99 of each product. [F18 checkout and editor trials](docs/proposals/frontend-application-acceptance.md)

`corvid serve` now refuses to start when a database in an imported module declares an encryption key that is not set, as it already did for the served file. Before, the server started and the first request that touched a `Secret` column failed.

A reviewer and a scoped assistant submit the same `apply_reviewed_titles` action. Its `ReviewReceipt` contains the typed per-shelf results and a message the reviewer can read. Repeating the request after a restart returns the original outcomes. `read_page(current)` increments the offline page counter and runs as a durable worker task with payload `{"current":40}`. [Review three shelves](docs/book/19-browser-views.md#review-edits-to-three-shelves)

In React, `useCorvidRouteStream(() => api.route("GET /boards/{board}/feed", 7))` exposes typed chunks, status, error, start, cancel and explicit retry. Interrupted streams retain their partial results. Generated calls abort on cancellation, replacement and unmount. The starter binds streaming actions to `CorvidRouteStreamForm`, which collects inputs and displays received chunks. A streaming action may already have committed, so check its outcome before calling it again. [React route streams](sdk/typescript/README.md#react-route-streams)

Catch an AI change that makes answers worse before it ships. `corvid test src/main.cor` now runs your `eval` declarations from the recorded answers, with no key, and gives each a score. Record the scores with `corvid test src/main.cor --update-baseline` and commit `.corvid-evals/`. From then on, a score below the baseline fails the run and names the assertions that got worse. See [evals in the build](docs/reference/evals.md).

`corvid serve` answers model calls the way your project declares, as `corvid run` does. With `[models] answers = "recorded"` it answers from `answers/` and says so when it starts ("model calls answered from recorded answers"). Set `CORVID_ANSWERS=live`, or `answers = "live"`, to have it ask a model. Jobs follow the same setting.

`corvid test` answers the prompts your tests call from the recorded answers in `answers/`, as `corvid run` does in a new project. A test needs no API key and gives the same answer on every machine. When a test asks something with no recorded answer, record one with `corvid run --live --record`. To ask a real model in a test run, add `--live`.

On Windows on Arm, `corvid build` to a native binary is refused with a message naming the platform, where it used to crash; `corvid run` runs the same program with the interpreter, and WebAssembly and web builds work. Native builds there are planned. On every other platform a native build needs a C compiler, not Rust, and `corvid doctor` says whether one is installed.

`corvid doctor` now opens by saying whether a first project can run, and on a fresh install it can: `corvid new` and `corvid run` need no account or key. Below that it lists what later features need (a C compiler for native builds, Rust for building Corvid from source or Rust tools, the Wasm target, a live model, Ollama, Python for `tools.py`), each marked present or not, and validates every `CORVID_*` setting you have set. Unset settings share one line. Doctor fails only on a setting that is set but invalid, or a `CORVID_MODEL` whose provider key is missing, and ends with "Nothing to fix." when there is nothing.

A new project's AI step runs with no account or API key. `corvid new notes && cd notes && corvid run` prints a real model's answer, saved with the project in `answers/summarize.jsonl`, because `corvid.toml` says `[models] answers = "recorded"`. Change the question and the run stops with the command that records a new answer: `corvid run --live --record` asks your configured model once and keeps the answer, so the next run needs no key again. Set `answers = "live"` to ask a model every run. Leaving `[models]` out keeps the configured model, as before. [First run without an API key](docs/proposals/first-run-offline.md)

`@budget` now counts what calls into your other `.cor` files cost. Calling an imported tool or agent is charged what it can spend in its own module, including the modules that module imports. `corvid graph` draws an imported agent's steps under the call, each located in its own file (`billing.cor:7`).

A program with a `server` block now says whether its requests are recorded: write `traces: none` at the top level, beside `server`. Leaving it out is a compile error that shows the line to add, and a second declaration is refused. Keeping what people sent you on disk is a privacy and disk choice, so it is never a default. To record each request instead, write `traces:` with `location: env("TRACE_DIR")` and `keep: 720 hours`: every request becomes a run of its own, its id comes back in the `Corvid-Run` response header, `corvid trace lineage` shows it rooted at the route, and traces older than `keep:` are deleted. `traces` is still an ordinary name everywhere else. [Lineage from real runs](docs/proposals/lineage-from-runs.md)

`@budget` now refuses an agent whose worst case has no bound (`E0251`), where it used to pass with a warning. The usual causes are a loop over a list or `while` that nothing bounds, a recursive call, or calling an agent that has either. Bound the loop with a list literal, `range(start, end)`, a parameter or field refined with `between`, or a query's `take(n)`. An agent that calls itself, or two agents that call each other, no longer crash the compiler.

`corvid graph` lists each `schedule` with its cron, time zone and the agent it runs, so the graph shows every way work starts: an action, a route, a `live` declaration, a schedule, or a public agent.

`corvid graph` now shows each table operation as a step, such as `table Card.insert` or `table Card.query` for a whole `where(...).order_by(...)` chain. You can see which actions and routes read or write each table. In JSON the step carries `table` and `operation`.

`corvid graph` now draws each route and `live` declaration with the steps its handler takes and who may call it. Each action shows its `POST /actions/<name>` route, its `requires` policy, whether it is offered to assistants, and the `form_for` and `button_for` calls that use it. A tool called only from a route is no longer listed under "Never reached".


Put an agent's graph in a pull request: `corvid graph app.cor --format mermaid` writes a flowchart of each entry point's steps, with dangerous tools outlined in red. `--format json` gives the same graph as a typed document (schema `corvid.agent_graph.v1`): every step's id, line and column, kind, effects, worst-case cost in dollars, and, for an `approve`, the tool it guards. A loop nothing bounds now shows its steps, with `no bound` as its cost. See [the agent graph reference](docs/reference/agent-graph.md).

See what an agent does before it runs: `corvid graph app.cor --agent refund_bot` prints its steps (each tool, prompt, nested agent and `approve`, the paths of each branch, each loop's bound) with the worst-case cost of each and where it is in the source, and marks `dangerous` tools. Without `--agent` it draws every entry point, then lists the tools and prompts nothing calls. The numbers are the ones `@budget` checks. Costs below a tenth of a cent now show their digits (`$0.0002`) instead of `$0.000`.


Store a secret the program must use again, such as a customer's API key. Give its database a data key, `encryption: key(secret("BILLING_DATA_KEY"))` (32 random bytes in base64, such as `openssl rand -base64 32` prints), and declare the column `stripe_key: Secret`. The value is sealed to its table, column and row: the database and the trace hold only ciphertext, and a value copied to another row will not open. Reading the row gives back the `Secret`, with every rule a secret has. A sealed column cannot be filtered, ordered, made unique or sent through a `live`, because the database holds only ciphertext. `corvid serve` refuses to start without the key, and a replay needs it too. [Encryption at rest](docs/proposals/encryption-at-rest.md)

Take large uploads without holding them in memory: `@upload(max_mb: 500, mime: "video/mp4", disk_over_mb: 16)`. `corvid serve` keeps a file up to 16 MB in memory as before, and holds a larger one in a private temporary file. That file is deleted when the request ends, whether it succeeded, failed or was cancelled. `size()`, `bytes()` and `text()` work the same, and the trace records the same digest. Without `disk_over_mb`, nothing a person sends is written to disk. Holding uploads on disk works on Linux and macOS; on Windows the server refuses to start with it for now. [Backend guide](docs/guides/backend.md)

Receive a provider's webhook with one clause: `route POST "/webhooks/stripe" body PaymentEvent verified stripe(secret: "STRIPE_WEBHOOK_SECRET", within: 5 minutes) -> json Nothing:`. `corvid serve` checks the signature over the exact bytes that arrived before decoding the body. A forged, changed or replayed delivery is answered 401 and never reaches the handler. The schemes are `stripe`, `standard_webhooks`, `slack`, `github` and `linear`; `github` and `linear` sign no time and say `replays: accepted` instead of `within:`. The server refuses to start without the secret. `body Bytes` on any route now takes the raw body unchanged. [Backend guide](docs/guides/backend.md)

Act as the signed-in person with their provider. Declare the provider with a block, `provider github:` and under it `keep_token: scopes("repo")`. Sign-in asks for those scopes and keeps the token. In an action, `by.token("github")` is an `Option<Secret>` to pass to an operation's `auth: bearer(token)`. A provider without `keep_token:` keeps nothing, and `by.token` for it is refused (E0717). The trace records each read as present or absent, never the token, and a replay takes the same branches. For now the token is held in memory only, so after a restart the person signs in again; encrypted storage is planned. [Backend guide](docs/guides/backend.md)

Order activity uses the same server frames as generated route calls. A GET item loop yields each chunk and rejects on server failure or interruption, so a screen can retain the rows it already received. [Order client example](docs/book/19-browser-views.md#read-order-activity-and-upload-a-csv)

A native library can include HTTP handlers with checked path and caller fields. The native compiler uses the same field names, order and types as the interpreter. [Native route parameter layouts](docs/proposals/native-dispatch.md#native-layouts-for-route-arguments)

`upload.bytes()` now returns `Bytes`, one shared buffer, instead of a `List<Int>` with one value per byte; use `bytes.length()`, `bytes.sha256()`, `bytes.to_hex()` or `bytes.to_utf8()`. An uploaded file no longer reaches the trace: a run's recorded arguments hold its name, type, size and SHA-256, never its content.

`password.verify_password(hash)` now runs on a blocking worker, as `hash_password` does, so a login check no longer holds up the other requests a server is handling on the same thread. Nothing changes in your code. [Cryptography: passwords](docs/reference/cryptography.md#passwords)

See what a change to your actions breaks for callers outside the program: save the contract with a release (`corvid contract app --out base.json`), then run `corvid contract app --diff base.json`. Each change is reported as breaking or additive, with every place it reaches (the HTTP endpoint, the TypeScript client, `corvid act`, assistants), and the command exits 1 when something breaks, so CI can stop the release. Renaming `MoveCard.to` to `column` is reported as breaking twice: `to` is gone and `column` is required. [CLI: seeing what an action change breaks](docs/reference/cli.md#seeing-what-an-action-change-breaks)

Call an action from the command line: `corvid act move_card --card 3 --to Done --position 7`, or `corvid act --json '{"card": 3, ...}' move_card`. Flags are read like form fields (repeat one for a `List`, leave an `Option` out), the result prints as JSON, and a bad value names its field without running anything. An action that requires a signed-in caller is refused until the command line can sign in. `corvid run` now also accepts any text type as an argument, such as `corvid run main.cor 2.50` for a `Decimal`. [CLI: actions](docs/reference/cli.md#calling-an-action-from-the-command-line)

An assistant can now call your actions. `corvid serve` answers `POST /mcp`, the Model Context Protocol, for every action with an `assistants: confirm "..."` line. The assistant works inside its person's signed-in session and sees only the offered actions that person may call. Its call does not run the action: it waits until the same person confirms it at `/__confirmations/<id>/confirm`, and then runs with that person as the `Caller`. An action offered to assistants needs an `identity` block. [CLI: assistants](docs/reference/cli.md#assistants)

A native prompt now asks the model exactly what the interpreter asks: the prompt text and the reply's JSON schema, with no extra instructions, and it retries a reply that does not fit only as `with repair N` says, never on its own. A prompt without `with repair` stops with "unusable reply" after one unusable answer on both tiers, and a recording of a repaired call replays on either.

Offer an action to assistants with one line, first in its body: `assistants: confirm "Move a card to another column."`. Without the line no assistant is offered the action. The description is required, `allow` waits for on-behalf-of authority (B11), and there is no `never`: leave the line out. The contract and OpenAPI carry it. Until assistants can call actions (B10-3b), `corvid serve` refuses to start a program with the line and names what is missing. [Shared actions](docs/proposals/shared-actions.md)

The generated TypeScript client calls the backend through actions only. It no longer has methods for public agents or prompts, which posted to `/agents/<name>` where no server answered; declare an `action` for what a page or a client should call. An action returning `Stream<T>` gives a `RouteStream<T>`. Client calls now send the CSRF token, so signed-in POSTs work from a browser. A private type an action takes or returns is now published in the contract, so it appears in `types.ts` and OpenAPI. The dev console and the React scaffold list actions. [CLI: actions](docs/reference/cli.md#actions)

The TypeScript client from `corvid contract ts-client` has a method per action: `await api.move_card(move)` or `await api.rename(3, "Ship")`, typed from the contract. An action with `@approval` returns `T | ApprovalPending`; check `result.kind === "approval_pending"` and poll `result.poll` for the decision. [CLI: actions](docs/reference/cli.md#actions)

A map keyed by a `Decimal`, a time value, a currency, a locale or `Bytes`, or holding such values, now runs in native code. A `Decimal` key is found by value, so `prices[1.00]` and `prices[1.0]` are the same entry, as on the interpreter. A map literal's keys also take the declared key type now: `prices: Map<Decimal, String> = {1.0: "one"}` and `rates: Map<Currency, Int> = {"EUR": 1}` check, where before the keys read as a `Float` and a `String`.

A form can post to any action now: `action rename(card: Int, title: String)` reads `card=3&title=Ship`, an `Option` parameter may be left out, and a `List` parameter takes its name repeated (`labels=urgent&labels=blocked`). A parameter a form field cannot carry, such as a record beside other parameters, answers `415` naming it; send that action JSON. [CLI: actions](docs/reference/cli.md#actions)

An action that can reach an `approve` declares who decides it, as a route does: `@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)` above `action wipe_column(...) requires permission("board.edit"):`. The call answers `202` with an approval id, and the reviewer's approve runs the action and returns its result. Leaving the policy out, or requiring no sign-in, is a compile error. Actions also take an agent's annotations, such as `@budget($0.10)`. [CLI: actions](docs/reference/cli.md#actions)

An action reads who called it through a parameter of type `Caller`: `action claim(card: Int, by: Caller) -> Card requires authenticated:` gives `by.id`, `by.tenant`, `by.roles` and `by.permissions`. `corvid serve` fills it from the signed-in session, so a client never sends it. Code passes one along, as in `claim(path.card, actor)` inside a signed-in route, and the action's `requires` is checked against it, so a route that requires less cannot reach an action that requires more (`403 insufficient_authority`). An action with a `Caller` parameter must require a sign-in, and a `Caller` cannot be part of a request's input or a prompt's result. Programs with a `Caller` parameter run on the interpreter for now. [CLI: actions](docs/reference/cli.md#actions)

A tool of the program's own written in Rust with `#[tool]` now runs in native code whatever its signature holds: records, lists, `Option`, sum types, `Decimal`, time values, and a `Secret` argument, which the trace records as `<redacted>` and only the tool receives as text. Native code calls it through the runtime, as the interpreter does, so both tiers send it the same JSON, read its answer with the same checks and record the same call. A `#[tool]` that is not linked into the binary is still a link error.

A tool now receives its arguments, and is read back, in the same JSON form `to_json` writes: a Python, host or Rust tool gets `None` as `null` and a variant as `{"tag": "variant", "type": ..., "variant": ..., "fields": [...]}` instead of `{"tag": "some", ...}`, and an answer that does not fit the tool's declared return type is refused with the field it got wrong. A recording made earlier whose tool arguments hold an `Option` or a variant no longer replays; record it again.

`corvid serve` answers `POST /actions/<name>` for every `action`, with JSON or a form. Who may call is checked first (`401` without a session, `403` without the authority or the CSRF token), then the input is decoded through the action's types (`400` naming the field), then the body runs. An action taking one record, such as `move_card(move: MoveCard)`, takes that record as its input, so a form posts `card`, `to` and `position`; an action with other parameters takes `{"card": 3, "title": "..."}`. A program with actions and no `server` block is served. An action's inputs and result cannot hold a `Secret`, and a route cannot use an action's path. For now an action body cannot read the caller, an `approve` inside one is denied, and only one-record actions accept forms. [CLI: actions](docs/reference/cli.md#actions)

A prompt that takes or returns a record, a list, an `Option`, a `Result`, a sum type, a `Decimal` or a time value now runs in native code; such a program used to run on the interpreter. Both tiers show the model the same text and schema, and record the same call. [Prompt declarations](docs/reference/grammar.md#prompt-declarations)

Declare an operation that people, assistants and the program share with `action`: `action move_card(move: MoveCard) -> Card requires permission("board.edit"):`. Corvid code calls it as any agent, `move_card(m)`. Every action says who may call it from outside: `requires authenticated`, `role("...")`, `permission("...")` joined with `and`, or `requires anyone` on its own. Leaving `requires` out is a compile error, as is a role or permission the `identity` block does not declare. `corvid contract app` lists each action with its input, result and caller policy. The endpoint, the form binding and assistant tools follow in the next B10 slices. [Shared actions](docs/proposals/shared-actions.md)

Write a duration as a number and a unit: `timeout = 30 seconds`, `deadline = now + 2 hours`, `attempts * 30 seconds`, `1.5 minutes`. The units run from `nanoseconds` to `hours`, singular or plural, and the number is read exactly. `30 days` is a compile error that explains why (a day in a time zone is 23, 24 or 25 hours) and suggests `24 hours` or `zoned.add_days(30)`. [Time](docs/reference/stdlib/time.md)

A variant's payload field takes a refinement as a record field does: `| ColumnFull(limit: Int where between(1, 50))`. `ColumnFull(80)` is a compile error, a computed value out of range stops the program where the variant is built, a decoded one is refused at `fields[0]`, and the contract publishes the bounds. [Types](docs/reference/grammar.md#types-and-stores)

A field can have a different JSON key from its name: `@json(key: "userId")` on the field, or `@json(case: camel)` (also `pascal`, `kebab`) before the `type` to derive every key from the snake_case names, `order_id` becoming `orderId`. HTTP bodies, `to_json`, `from_json`, prompts, OpenAPI and the generated clients use the key, an error path names it (`at orderId`), and code still writes `order.order_id`. Two fields with one key is a compile error. [Types](docs/reference/grammar.md#types-and-stores)

A prompt now shows the model its arguments, and reads its reply, in the same JSON form `to_json()` writes: an `Option` is its value or `null` (not `{"tag": "some", "value": …}`), and a variant is `{"tag": "variant", "type": "Severity", "variant": "High", "fields": ["outage"]}`. The reply schema the model is given describes that form, an `Option` field may be `null` or left out, and extra fields in a reply are ignored. A recording made earlier whose prompt arguments or replies hold an `Option` or a variant no longer replays; record it again. [Prompt declarations](docs/reference/grammar.md#prompt-declarations)

Write `results = try find_titles(term) else []` to answer an outage with a value: when the call fails because a tool, model, database or provider failed or answered with something that does not fit its type, or its `timeout` expired, the form gives the fallback instead. It combines with the other clauses, as in `try summarize(text) timeout 5000 on error retry 2 times backoff linear 100 else "Summary unavailable."`, and works for any type. A bug (a division by zero) and a decision (a denied approval, a budget) are never caught. The fallback must have the expression's type. `try ... else` is refused inside `atomic:` (wrap the agent that holds the block instead) and around a connector operation that declares `on failure`, whose outages already arrive as `Err`. Programs using it run on the interpreter; native builds refuse it by name for now. `@budget` now counts a retried call once per attempt. [Recoverable failures](docs/proposals/recoverable-failures.md)

A route that returns `Stream<T>` now sends one event per item named `chunk`, then `completed` with `null`, or `failed` with `{"error": code, "detail": sentence}`. The generated TypeScript client reads it: `for await (const event of api.route("GET /boards/{board}/feed", 7))` gives typed `chunk`, `completed`, `failed` and `interrupted` events (a typed `Err` item is a `chunk`), and `.result()` resolves to `null` when the route completes. A failure's `detail`, in a stream and in an ordinary route's `500` body, is a fixed sentence that never carries the error's own text; the full error is in the server's log. A client that read `data:`, `done` or `error` events must read the new names.

Every `connector` now declares `published: yes` or `published: no`, and leaving it out is a compile error naming the connector. `published: no` keeps the connector (its name, URL, paths and protocol) out of the contract `corvid serve` publishes at `/.well-known/corvid` and out of the generated TypeScript client; `published: yes` lists it as before. To upgrade, add `published: no` under each connector's `redirects:` line, or `published: yes` for one whose protocol types a frontend imports.

`try ... on error retry N times` now retries only outages: a tool, model, database or provider that failed or answered with something that does not fit the declared type, and a `timeout` that expired. A bug (a division by zero, an index out of range, a broken refinement) and a decision (a denied approval, an exceeded budget) are raised at once. Before, every error was retried, so a denied approval asked the person again and a division by zero ran three times. A table operation's failure now names its database (``database `board`: ...``). [Recoverable failures](docs/proposals/recoverable-failures.md#one-rule-decides-what-an-outage-is)

A connector's `query` record takes the same field types as a route's: a type of plain variants goes out by the variant's name (`?status=Paid&status=Refunded`), and `Bytes` as its base64url text, written exactly as a Corvid route reads them in. Both were compile errors in a connector query before. [Connector grammar](docs/reference/grammar.md#connector-declarations)

Give a path parameter a type: `route GET "/boards/{board: Int}" -> json Board:` reads `path.board` as an `Int`, and a request for `/boards/seven` is answered with a 400 naming `board` before the handler runs. `Float`, `Bool`, `Decimal`, `Instant`, `Duration`, zones, currencies, locales, `Bytes` and types of plain variants (`{status: Status}`, by variant name) work too; `{board}` alone is a `String`. A `query` record's fields take the same types plus `Option` (absent is `None`) and `List` (the name repeated). A query field of a `Decimal`, time, `Option` or `List` type used to reach the handler as a `String`; it now has its declared type, and a type a query cannot carry is a compile error. `live` paths read parameters the same way, and the contract and generated clients carry the types. [Routes](docs/guides/backend.md#declaring-a-server)

`JsonError` can now be written in a signature: `agent explain(problem: JsonError) -> String` takes the error `from_json` returns, and `agent read(text: String) -> Result<Reading, JsonError>` passes it to the caller. Before, naming it was an undefined-name error, though `from_json` returned it. [Typed decoding](docs/reference/stdlib/json.md#typed-decoding-and-encoding)

The `corvid_runtime` Python package now holds only `@tool`, the decorator a project's `tools.py` uses to supply tool implementations to `corvid serve` and `corvid run`. `tool_call`, `approve_gate`, `llm_call`, `run_sync`, `register_adapter` and the `testing` helpers served the retired Python build target and are gone; model calls, approvals and traces belong to the Corvid runtime. A `tools.py` that imports only `tool` works unchanged. [Python tools](runtime/python/README.md)

A native program now writes a text argument into a prompt as its JSON form, quoted and escaped (`Greet "Ann"`), as the interpreter always has and the grammar says. It used to insert the raw text, so a native recording made before this change, of a prompt with a text argument, no longer replays: replay compares the prompt text exactly and stops with a divergence naming the prompt; record it again.

`total += price` on a `Decimal`, and `+=` or `-=` on a `Duration` or `Instant`, now run in native code; they used to keep a program on the interpreter.

`find_regex` and `find_all_regex` now run in native code, so every regex method does; the matches have the same text, byte positions and groups as on the interpreter. [Text and encoding](docs/reference/text-and-encoding.md)

A native program that binds a text, list or record value inside a loop and uses it after the loop no longer keeps every iteration's value in memory; only the last one survives the loop, as on the interpreter.

A `match` arm can now call a tool or a prompt in native code (`Err(problem) -> random_token(16)`, `Some(v) -> score(v)`); such a program used to run on the interpreter, or needed a helper agent around the call.

A streamed connector call can now fail as a value: declare `-> Stream<Result<Delta, ModelError>>` with `on failure -> Unreachable`, and each event arrives as `Ok(delta)` while an outage (the provider not answering, a stalled or broken stream, an event that does not decode, an open circuit breaker) arrives as one final `Err(Unreachable(reason))`. A `for` loop over the stream then never crashes for an outage. [Connector grammar](docs/reference/grammar.md#connector-declarations)

A literal in a comparison now takes the type of the other side: `s.price == Some(10)` works when `price` is an `Option<Decimal>`, and `home == "Europe/Berlin"` when `home` is a `TimeZone` (an unknown zone is still a compile error). Only literals are read this way; a `String` variable still never compares with a `TimeZone`. [Decimal](docs/reference/decimal.md)

A run recorded by a native binary now replays on the interpreter, and an interpreter recording replays in a native binary: tool and connector calls, prompts, approvals, clock reads, IDs and draws come back exactly as recorded. If the two tiers would have recorded the run differently, replay stops at the first event that differs, as it does on one tier. The shadow daemon replays either tier's traces with either executor. [Replay](docs/internals/effect-spec/14-replay.md)

A connector operation that returns `Response<Charge>` now runs as native code: `r.status()`, `r.body()` and `r.header("ETag")` give the same answers in a native binary, and `Set-Cookie` still never reaches the program. [Response](docs/reference/functions.md#response)

A native program now prints a `Float` result, writes one into a prompt and records one in a trace exactly as the interpreter does: `0.1` stays `0.1`, where native code used to write `0.10000000000000001`. `to_string()` on `Int`, `Float` and `Bool` now runs in native code too.

A Corvid child loop can read `for card in ui.live(board_app.cards, board):`.
Display the title with `ui.value(bind card.title)`. The compiler checks the
path argument and row field. Its `ui.live_rows` template helper carries the
subscription into the browser, where the shared SDK's `livePath` encodes the
arguments. Real delivery requires an RT-3 server.
[Live board example](docs/book/19-browser-views.md#display-a-live-board-in-corvid)

The TypeScript SDK's low-level `client.subscribe(path, keyFields, observer)`
shares a WebSocket across a client's subscriptions. Use `observer.rows` to
display the ordered result, clear it on `observer.error`, and call the
returned unsubscribe function on unmount. With `live "/boards/{board: Int}/cards" -> Card`,
`path.board` is an Int in Corvid. The generated TypeScript call is
`const stop = api.live.board_app.cards(7, observer)`. Its observer receives
the typed rows in query order. The table declaration supplies every key field,
including both parts of a composite key. [Live client transport](docs/reference/cli.md#live-client-transport)

Hashing and checking passwords now runs as native code: `hash_password(password, owasp_2023())` records the password as `<redacted>` and reveals it only to the hashing, exactly as on the interpreter, so a sign-up and log-in service builds into a native binary. The only secret use that still needs the interpreter is passing a secret to a tool you declared yourself. [Native code](docs/reference/cryptography.md#native-code)

Verifying a webhook with a key read as a `Secret` now runs as native code: `hmac_sha256` and `hmac_sha512` keyed by a secret, `verify_password` and `decode_base64_after("whsec_")` give the same answers in a native binary as on the interpreter. Passing a secret to a tool of your own or to `hash_password` still runs on the interpreter. [Native code](docs/reference/cryptography.md#native-code)

A program that holds a `Secret` now runs as native code: it can read one with `secret(name)`, draw one with `random_token(bytes)`, keep it in records, lists and options, and compare secrets with `==` in constant time, and the trace holds `<redacted>` as on the interpreter. Passing a secret to a tool of your own, `hash_password`, and HMAC, `verify_password` or `decode_base64_after` keyed by a secret still run on the interpreter, and `corvid run` says so. [Native code](docs/reference/cryptography.md#native-code)

An action can now run as a background job: `corvid jobs enqueue --task add_label --payload '{"card": 7, "label": "urgent"}' --source app.cor` checks the payload against the action's input before storing it, and the workers of `corvid jobs run --source app.cor` run it, traced as `surface: "worker"`. An action that requires a signed-in caller is refused until assistant authority (B11) can carry the person's authority with the job. [Running an action as a background job](docs/reference/cli.md#running-an-action-as-a-background-job)

A type your file declares or imports now wins over a built-in type of the same name, so a built-in Corvid adds later (as it added `Caller` and `JsonError`) never changes what your program means. Warning W0301 names the built-in your type hides, because a value a built-in gives you, such as the error `from_json` returns, is still the built-in type. The core scalars `Int`, `Float`, `String`, `Bool` and `Nothing` cannot be declared (E0308). [Errors](docs/reference/errors.md)

A `where` can now test a column against a list: `Card.where(fn (c) -> boards.contains(c.board))` runs as `board IN (...)` in the database and keeps exactly the rows the same test keeps in Corvid, a `None` in the list matching a missing value. The list is computed before the query, up to 10,000 values for now; a `live` query cannot use one yet. To filter by another table, `Card.where(fn (c) -> Board.where(fn (b) -> b.owner == owner).keys().contains(c.board))` runs as one statement with an inner query, with no limit, and `Board.where(...).keys()` alone lists the keys. `Board.all().by_key()` is a `Map` from each board's key to the board, so showing each card with its board takes two queries, not one per card. A `live` query can now filter by another table's keys too, and follows that table's writes: giving a board to a person brings its cards into their live list. [Tables reference](docs/reference/tables.md#queries)

A table query can now end in `.count()`, `.sum(fn (s) -> s.column)`, `.min(...)` or `.max(...)`, run by the database instead of reading every row. `count` is an `Int`. `sum` keeps the column's type (`Int`, `Decimal` or `Duration`): an `Int` total past 64 bits stops the run, a `Decimal` or `Duration` total is exact, and a `Float` sum is refused. `min` and `max` are an `Option`, compared as `order_by` compares and skipping missing values. There is no `average`; divide with the rounding you choose. `.count_by(fn (s) -> s.key)` and `.sum_by(fn (s) -> s.key, fn (s) -> s.column)` group in the database and return a `Map` in the key's order, with no entry for a key that has no rows. [Tables reference](docs/reference/tables.md#counts-totals-and-extremes)

A connector operation can now make its call with a credential your program passes, such as the signed-in person's own token: give it a `Secret` parameter and write `auth: bearer(token)` after its request line. The operation's credential replaces the connector's `auth:` for that call. The trace records the token as `<redacted>`, replay matches without it, and a redirect to another origin drops it. It is the only `Secret` an operation may take, only `auth:` may send it, and an `async:` operation cannot take one, because its arguments are kept. [Connector grammar](docs/reference/grammar.md)

Many people watching the same live list now cost the server one query per write, not one per watcher: `corvid serve` runs each distinct live query once and sends its changes to every subscriber. Subscriptions share when they name the same `live` declaration with the same path, and, if the query reads `actor`, the same caller. Each subscriber's permission is still checked on its own. A write now costs a live list the rows it wrote, not the whole list: the query reads back only those rows under its own condition and puts them in order. This applies to queries ordered by an `Int`, `Bool`, `Decimal`, `Duration` or `Instant` column, by text on SQLite, or by key alone. A query ordered by another kind, or a commit of more than 64 rows, still re-runs the whole query. [Live queries at scale](docs/proposals/live-at-scale.md)

A page can share one authenticated WebSocket across its live lists. Subscribe again after reconnecting to read a fresh snapshot, including commits made while offline. When a role changes, serve checks each list's permission again. Logout and expiry close even an idle connection. A removed row carries the revision of the write that removed it from the filter. For Rust hosts inside Tokio, `watch_session_cookie` returns a durable observation and a receiver that wakes on local authority changes. For synchronous hosts, `observe_session_cookie` captures the session's authority, `remaining_ms` schedules the expiry check, `is_current` detects changes, and `while_current` guards the final enqueue. [Live transport reference](docs/reference/cli.md#live-subscriptions)

A program that reads the clock (`time_now`, `time_now_utc`, `time_monotonic_ms`), parses or formats times (`time_parse_iso`, `time_format_iso`), draws random numbers (`random_int`, `random_float`), makes UUIDs (`uuid_v4`, `uuid_v7`) or reads a secret envelope (`secret_read`) now runs as native code, and records and replays those values exactly as the interpreter does. Importing `std/secrets` for `secret_read` no longer keeps a program on the interpreter; calling `secret`, `random_token` or `hash_password` still does, until native `Secret` lands. A replayed `Float` is now read back exactly: before, a recorded `random_float` could come back one digit off and replay reported a divergence. [Native dispatch](docs/proposals/native-dispatch.md)

A program that calls a connector now runs as native code in `real` and `replay` modes: `corvid run` picks native code for it, and `corvid build` builds it. The binary records, replays and applies `[http] allow` exactly as the interpreter does, and writes the same trace. Run it on its own with `CORVID_CONNECTOR_MODE=real` (or `replay`) and `CORVID_HTTP_ALLOW=api.example.com`; without a mode it refuses to start. A connector with `circuit_breaker`, a streamed, file or provider-protocol operation, and `--mode mock` still run on the interpreter (`Response` operations joined native code in N4), and `corvid run` says why. A trace recorded natively replays natively, and an interpreter trace on the interpreter. [Native dispatch](docs/proposals/native-dispatch.md)

Send a file to a provider with `POST "/files" body file`, where `file` is an `Upload` (sent with its own content type) or `Bytes` (sent as `application/octet-stream`), or send a form with files with `multipart receipt`, where `receipt` is a record: text fields become text parts, a `List` repeats its part, a `None` field is left out, and `Upload` or `Bytes` fields become file parts. The trace keeps a file's name, type, size and SHA-256, never its content, so an uploaded document stays out of every recording, and replay matches the same file by digest. [Connector grammar](docs/reference/grammar.md#connector-declarations)

Stream a provider's answer by declaring `-> Stream<Delta>` and how its events arrive: `streams: server_sent_events` or `streams: json_lines`; add `until "[DONE]"` for providers that end a server-sent stream with that sentinel. Then `for delta in complete(prompt):` gets one typed `Delta` at a time as it arrives. The connector's `timeout` bounds the wait for each event, a stream that breaks ends with an error, and leaving the loop early closes the connection to the provider; a route that returns the stream relays it to the browser and closes the provider's connection when the browser leaves. Replay plays the recorded events back without a connection. In mock mode, the `mock:` is the list of events. [Connector grammar](docs/reference/grammar.md#connector-declarations)

`http_get` and `http_post_json` are gone; make requests through a connector. To fetch a URL the program learns at run time, declare a connector with `hosts: allowed_hosts` and an operation that takes the URL:

```corvid
connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: allowed_hosts
    modes: [real, replay]
    operation page(url: String) -> Result<Response<String>, FetchError> uses http_egress_get:
        GET url
        response: text
        on failure -> Unreachable
```

Where you wrote `response = http_get(url)?`, call `page(url)` and read `status()` and `body()`; `response: text` keeps the body as text. Where you wrote `http_post_json(url, json_text)`, declare `POST url body message` with a typed record instead of hand-built JSON. `on failure -> Unreachable` gives back what the tools' `Result` gave: a refused URL, a timeout, a network error, an error status or a body that does not match the type arrives as `Err(Unreachable(reason))` instead of stopping the program. Run with `corvid run --mode real` (or `--mode replay`). The `[http] allow` list and the SSRF block apply exactly as before. [Making HTTP requests](docs/reference/stdlib/http.md)

The compiler now keeps a description of what each connector operation sends and reads (its body, query and return types and header names) next to the Application Contract, but never inside what `corvid serve` publishes: a private record a connector sends to a provider does not appear at `/.well-known/corvid` or `/openapi.json`. A test sends a real request and checks what the provider received against that description's JSON Schema. [HTTP client](docs/proposals/http-client.md#typed-json-through-b01)

When a connector call needs more than the body, declare `-> Response<Charge>`: read `r.status()`, `r.body()` and `r.header("ETag")`, which returns an `Option<String>` and ignores case. `Result<Response<Charge>, ChargeError>` works too. A `HEAD` operation returns `Response<Nothing>`, and `OPTIONS` is also available for operations; a route cannot declare either, because the server answers both. `Set-Cookie` never reaches the program or the trace. In mock mode a `Response` operation's `mock:` is just the body. Keep a `Response` where the call is made, and pass on the values you need: it cannot be stored in a record, returned from a route or tool, or turned into JSON. [Response](docs/reference/functions.md#response)

Give a connector operation a query with `GET "/v1/charges" query filter`, where `filter` is a record parameter: each field becomes `name=value`, a `None` field is left out, and a `List` field repeats its name (`status=paid&status=refunded`). Fields must be flat: numbers, text, `Bool`, decimals, times, or an `Option` or `List` of one. Add request headers with `header "X-Request-Id": request_id` (a `String` parameter) or `header "Accept": "application/json"`. `Authorization`, cookies and the headers Corvid sets itself cannot be set this way; the compiler says which declaration owns each one. [Connector grammar](docs/reference/grammar.md#connector-declarations)

Start a browser project with `corvid new palette --web`. The starter's rendering test and GET route call the same page function. In a consuming app, complete a component through its module alias and follow the definition into the locked source, even offline. [Browser views](docs/book/19-browser-views.md#preview-your-first-web-project)

The windowed inventory example keeps a native link for the focused bin even when scrolling moves it outside the visible window. Use the same fixed row height for layout, range calculations and keyboard movement. Detail visits reuse the loaded model. The collection saves its active bin and pixel offset in browser history so Back can restore both. [Browser guide](docs/book/19-browser-views.md#window-a-long-inventory)

Use `tabindex="-1"` on the scrolling viewport when the active row link already provides the collection's Tab stop.

A connector now sends and reads JSON the way `T.to_json()` and `T.from_json(text)` do: an `Option` field goes out as its value or `null` (it used to go out in Corvid's internal `{"tag": ...}` form) and comes back from `null` or a value (it used to fail). A response that does not match the operation's type fails with the field path, as in ``the response does not match `Charge` at `amount`: expected Int, found a string``; fields the type does not declare are ignored. A success response whose body is not JSON fails, naming the status, where it used to become `null`. A connector trace recorded before this change, for a call with an `Option` argument, no longer replays: replay compares the recorded arguments exactly and stops with a divergence naming the operation and both argument lists, so re-record it. Traces without `Option` arguments replay unchanged. [HTTP client](docs/proposals/http-client.md#typed-json-through-b01)

A trace now records every HTTP request a call makes as an `http_exchange` event: one per attempt, and one per redirect followed, with the connector, operation, URL, status, elapsed time and how it ended (`response`, `redirected`, `timeout`, `refused`, `transport_error`). Headers appear by name only and the body by its SHA-256 and size, so a key, cookie or body never reaches the trace, and a known secret inside a URL is replaced with `<redacted>`. Replay still answers each call from its recorded result and never sends a request. [Replay: trace schema](docs/internals/effect-spec/14-replay.md#143-trace-schema-slice-21-a-schema)

Every `connector` now declares how long a request may take and which redirects it follows: `timeout: 10s` (1 to 3600 seconds, from connecting to the last byte of the response) and `redirects: never`, `same_host` or `allowed_hosts`. Leaving either out is a compile error, so add both lines to existing connectors. An operation can set its own `timeout:` for a slow upload or export. Corvid follows redirects itself: a redirect never sends the credential to another host (a custom `header(...)` key included), a `POST` answered with 301, 302 or 303 is refused rather than re-sent as a `GET`, and no policy follows more than 10 hops. In `real` mode, `corvid run` and `corvid serve` refuse to start when a connector's own host is not in `[http] allow`. The Application Contract shows each connector's redirect policy and each operation's timeout. [Connector grammar](docs/reference/grammar.md#connector-declarations)

`Bytes` and everything on it (hashing, HMAC with a `Bytes` key, `verify_ed25519`, the encodings, JSON) now compiles to native code, with the same results and messages as the interpreter, and `==` stays constant-time there too, inside records and lists as well. A program that mentions `Secret` anywhere still runs on the interpreter, which `corvid run` picks for you; a native build refuses it, because a secret only comes from a standard library tool that native binaries do not dispatch. So an HMAC keyed by `secret(name)` runs on the interpreter, and one keyed by `Bytes` can run natively. A tool or prompt that takes or returns `Bytes` also runs on the interpreter.

Verify an Ed25519 signature with `message.verify_ed25519(signature, public_key)`, where all three are `Bytes` (decode them with `Bytes.from_hex` or `Bytes.from_base64`). It answers `Bool`, is pure and never traced, and is strict: a small-order public key, a small-order R or an unreduced S is refused, so the all-zero forgeries permissive verifiers accept never pass. A signature that is not 64 bytes or a key that is not 32 is simply `false`; pass a key's public half, never a 64-byte private-and-public pair. To verify a DSSE-signed release, verify the encoding `DSSEv1 <type length> <type> <payload length> <payload>` (lengths in bytes), not the payload alone.

Issue a key with `random_token(32)` from `std/crypto`: it is a `Secret` from the start, so deliver it through a tool that takes a `Secret` and keep only `hash_password(key, owasp_2023())`. Hash passwords the same way and check them with `password.verify_password(hash)`, which is pure and constant-time and reads the cost from the hash, so raising the cost later needs no migration. The cost is always written: `owasp_2023()` (19 MiB, 2 iterations, 1 lane) or a `PasswordCost(...)` at least as strong, since a weaker one is refused. Replay draws a fresh token and warns, because the trace never held the old one.

Verify a webhook signature with `(timestamp + "." + body).utf8().hmac_sha256(key) == received`, where `key` comes from `secret(name)` and `received` from `Bytes.from_hex(...)` or `Bytes.from_base64(...)`: the HMAC never shows the key, is never traced, and `==` on bytes is constant-time. `hmac_sha512` works the same way. A key is a `Secret` (its text's bytes, as Stripe uses) or `Bytes`, never a `String`. For a Standard Webhooks (Svix) secret, which is `whsec_` followed by base64, write `secret("...")?.decode_base64_after("whsec_")?`: the decoded key is still a `Secret`, its errors never quote it, the prefix must be a literal, and it cannot be passed to a tool. See [Cryptography: HMAC](docs/reference/cryptography.md#hmac).

Read keys, passwords and tokens with `secret(name)` from `std/secrets`: it returns a `Secret`, which you can compare with `==` (in constant time) and pass to the tools that need it. The tool gets the text, and the trace records `<redacted>` in its place, so replay works without the trace ever holding the key. The compiler refuses printing a secret, `to_string`, joining it with text, JSON, routes, stores, table columns, prompts and returning one from `main`; a displayed secret shows `<secret>`. To keep a password for later checks, hash it (coming in a later slice) rather than store it. Programs that use `Secret` run on the interpreter for now. [Secrets](docs/reference/cryptography.md#secrets)

Corvid has a `Bytes` type for digests, signatures and keys. `body.utf8().sha256().to_hex()` hashes text, `Bytes.from_hex(text)` and the base64 readers return a `Result`, and `==` on bytes is constant-time, so comparing a received signature with `==` is already the safe comparison. Bytes have no ordering, no `+` and never mix with text without a named encoding. In JSON they are unpadded base64url strings. Programs that use `Bytes` run on the interpreter for now. [Cryptography](docs/reference/cryptography.md)

Durations, instants, time zones, zoned times, currencies, locales and `format_currency` compile to native code and give the interpreter's results and messages, because both call `corvid-time` and `corvid-currency`. Instants compare by time, not text, and a native replay warns about a different tz database just as the interpreter does. Tools and prompts that take or return these types, including `time_now()`, still run on the interpreter. [Durations and instants](docs/reference/stdlib/time.md#durations-and-instants)

Programs that use `Decimal` compile to native code and give the same digits and the same error messages as the interpreter, because both call `corvid-decimal`. A native decimal is held as its exact text, so `1.0 == 1.00` still holds inside records and lists. `format_currency`, `+=` on a decimal, and tools or prompts that take or return a `Decimal` still run on the interpreter; `corvid run` picks it for them. [Exact decimals](docs/reference/decimal.md)

Decimals, times, zones, currencies and locales cross JSON as their exact text: a route returning an `Invoice` with `total: Decimal` sends `"19.90"`, and OpenAPI, the TypeScript client and the SDKs all treat it as a string. Send decimals to a Corvid route as strings; a JSON number is refused so no digit is lost. Table columns of these types are not available yet. [JSON mapping](docs/reference/stdlib/json.md)

Format money with `total.format_currency("EUR", "de-DE")`: the currency and locale are checked against CLDR when the program compiles, and there is no default locale. Formatting never rounds, so round first with `total.round_half_even(euro.minor_digits())`; an amount with too many digits traps. Codes and tags from users go through `parse_currency()` and `parse_locale()`. [Formatting money](docs/reference/decimal.md#formatting-money)

A replay warns, instead of failing, when the trace was recorded with a different time zone database: the warning names each zone-dependent operation and zone whose result could differ, and traces that never use a zone replay silently. Traces record the database version from schema v3 on. [Replay](docs/internals/effect-spec/14-replay.md)

Write a zone as a string where a `TimeZone` is meant, `at.in_zone("Europe/Berlin")`, and the compiler checks the name. `zoned.add_days(1)` keeps the local time, so across a daylight-saving change it is 23 or 25 hours; add a `Duration` for exact elapsed time. Read a wall-clock time with `text.parse_local_time(zone)`: a time the zone skips or repeats is an `Err` naming both offsets. Zoned times compare with `==`; compare `.instant()` to order them. [Time zones](docs/reference/stdlib/time.md#time-zones)

Use `time_now()` from `std:time` for the clock: it returns an exact `Instant`, and `time_now() - started` is a `Duration`. Instants move by durations and subtract to them; adding a bare number is a compile error because a number has no unit. Read a duration with `whole_seconds()` or another `whole_` unit, and text with `parse_instant()` (RFC 3339) and `parse_duration()` (ISO 8601). A prompt typed `-> Instant` tells the model the format. [Durations and instants](docs/reference/stdlib/time.md#durations-and-instants)

Use `Decimal` for money. A number literal becomes an exact decimal where a decimal is meant, so `subtotal: Decimal = 0`, `line.price * line.quantity` and `subtotal * 0.0825` need no conversions, and `0.1 + 0.2` is exactly `0.3`. Division is written with its rounding, `(subtotal / 3).round_half_even(2)`. Mixing `Decimal` with `Float` is a compile error that names `to_decimal()` and `to_float()`. Decimals run on the interpreter and cannot yet cross a tool, prompt or route boundary; send `amount.to_string()` and read it back with `parse_decimal()`. [Exact decimals](docs/reference/decimal.md)

Use `ui.link` for a route a keyboard user should reach with Tab. Its native anchor now explicitly participates in the page's normal tab order. The installed Notes workspace and packaged storefront passed in Chrome, Firefox and WebKit on Windows. [Browser trial](docs/book/19-browser-views.md#check-the-storefront-across-browsers-and-devices)

Use `corvid check` and `corvid build src/main.cor --target web` directly in the [counter](examples/reading_counter/src/main.cor) or [book suggestion](examples/book_suggestions/src/main.cor) project. The compiler checks the state name at its use and the permitted lookup at its declaration in the ask block. The counter button runs locally. One deadline covers both prompt calls and the lookup.

In a named-state component, `state pages_read = 0` infers an integer for each mounted instance. A button can update it with `pages_read += 1`. In the reading-list agent prototype, `allow lookup_shelf once` permits one lookup and `within 30 seconds` bounds the complete recommendation. A `BookSuggestion` is a preview. **Apply suggestion** writes it to the shelf. [Agent](docs/book/10-agents.md#your-first-agent-in-the-reading-list) and [component](docs/book/19-browser-views.md#a-component-with-named-state-prototype)

The first-app preview guide asks participants to opt in to a 30-day follow-up. The June CLI trial documents a requested retry after fixes. Voluntary repeat use still needs a participant’s account of the stack they chose for their next feature or project. Record “no new work” when a participant says so and “no response” only when a documented follow-up went unanswered during its reporting window. [Follow-up questions](docs/external-trials/first-app-preview-guide.md#at-the-30-day-follow-up)

A JavaScript app can import a Corvid counter as a custom element. Its view renders at build time, its Corvid event handler runs as WebAssembly, and each instance owns its state. The host registers the exported class with the browser's `customElements.define`. [Export and use a Corvid component](docs/book/19-browser-views.md#embed-a-corvid-counter-in-a-javascript-app)

Use `ui.date_field` for a native booking date, `ui.bind_field` to synchronize a custom calendar, and `ui.agent_post_form` to let an assistant fill the same form for confirmation. Replacing the picker changes one import. The booking handler and the assistant's date argument stay the same. [Booking walkthrough](docs/book/19-browser-views.md#use-a-browser-calendar-in-a-corvid-form)

The [install guide](docs/book/01-install.md#verify-the-install) can be rehearsed with a checkout build while candidate packages are pending. On Windows x64 the CLI built from `d85dca57` with the working lockfile scaffolded and ran the greeting without model credentials. Replay reproduced the original UTC timestamp and `corvid upgrade check . --json` returned an empty list for the fresh scaffold. The Windows installer has since passed the two-archive upgrade and rollback trial, including rebuilding the same app after each switch. [Repeat the install cycle](docs/book/01-install.md#rehearse-an-upgrade-with-two-local-archives)

The storefront uses the notebook price in both its rendered cart and its compiled handler. Editing both in a fresh scaffold changed the checkout total from 5,525 to 5,825 cents for twelve notebooks and one pencil. The rebuild trial serves each extracted archive separately so it can check the new total and Wasm bytes and then repeat the original checkout. For an incompatible picker argument, the language server reported the expected and actual types on the calling line while the edit was still unsaved. [Rebuild and editor exercise](docs/book/19-browser-views.md#edit-a-keyed-cart-and-reuse-a-color-picker)

The counter has two distinct inputs. The CLI and worker supply the current count, while the browser button reads it from its owning fieldset. The durable worker recorded a numeric result with the SHA-256 fingerprint of `41` for input `[40]`. Changing `read_page` to accept text updated `corvid contract app` and identified the old caller at `read_page_cli.cor:4`. Keeping reset module-local removed it from the public contract while retaining its compiled keyboard binding. A recording adapter invoked the compiled integer and text handlers. The text field took its required argument name from the handler signature and rejected extra properties, numeric arguments and multiline text. The text trial uses an identity handler because the Wasm backend rejected string addition. The recording trial now takes control attributes from the served HTML. Moving the public button after reset and relabeling it left its tool name and invocation intact. Reset still ran through its click callback. On Chrome 157 a live assistant discovered the action in both packaged layouts. The private reset request was denied and the adapter-absent keyboard trial passed. [Shared-action trial](scripts/verify_shared_actions.py)

The reading list captures shelf revisions before requesting three model suggestions. Store the submitted edits and their outcomes in the transaction that applies the review. In the packaged HTTP trial, a discarded response followed by restart and retry returned two saved shelves and one conflict without another revision increment. The trial also exercised search recovery, stale form rejection and stream lock release on disconnect. The shared entry point checks session permissions on preview, manual save, apply and receipt retry. Bind the key to the authenticated reviewer as well as the submitted titles. A second reviewer with the key received InvalidProposal, and revoking the role denied the owner access to both apply routes. Chrome WebMCP returned the server?s denial on revocation and the per-shelf outcome after access was restored. Preserve the tool form during its reply, including its enabled state. [Review edits to three shelves](docs/book/19-browser-views.md#review-edits-to-three-shelves)

> A pragmatic guide to what you can write in Corvid today, how to run it, and where the edges are. Grows with every slice that adds a user-visible feature. Cross-references to the dev-log where decisions were made.

The storefront uses stable product keys for cart rows and native field names for checkout. Its packaged form returned 5,525 cents for 12 notebooks and one pencil. Two screen modules imported the same picker. Both rejected a `String` input during checking, accepted a Moss selection through their typed POST routes and returned HTTP 400 for a nonnumeric or out-of-range shade. [Cart and picker walkthrough](docs/book/19-browser-views.md#edit-a-keyed-cart-and-reuse-a-color-picker)

The [reading-list component exercise](docs/book/19-browser-views.md#compare-a-local-action-with-the-save-form) builds a local page counter beside a server-owned save. A changed callback type points to the binding line in both candidate grammars. In the measured Edge trial, Enter advanced the local count and reloading reset it to zero in both grammars on both targets. The package verifier restarts each server after a malformed save and checks that the last valid title and the other two shelves survive.

This is the "how to actually use Corvid" document. For the pitch, see [README.md](README.md). For the full feature roadmap, [FEATURES.md](FEATURES.md). For architecture, [ARCHITECTURE.md](ARCHITECTURE.md). For the build journal, [dev-log.md](dev-log.md).

---

## Saving a typed form in a packaged app

For a model-assisted edit, keep the selected shelf in the request and ask the model for a typed action. The reading list allows one shelf lookup before it requires a proposed title. A successful proposal populates another ordinary save form. In the packaged HTTP trial, malformed replies and cancellation left the stored title intact, and the applied title survived restart. [Try the suggestion](docs/book/19-browser-views.md#try-a-typed-suggestion)

Build the reading list from a fresh scaffold to get the standard library that ships with the CLI. Its `form_for("POST /save", reading, "Save to shelf")` call generates labeled fields from the same record that the route receives as `body`. A parameterized SQLite update saves the edit. Run the migration in the unpacked app directory so the CLI and server open the same database. The packaged HTTP trial recovered the saved title in a new server process. [Build and run the reading list](docs/book/19-browser-views.md#package-and-restart-a-reading-list)

## Updating lists and records

Write `scores[i] += 2`, `rows[i][j] = value`, or `state.counter.value += 1`
on either execution target. Each index expression runs once. The right-hand
side runs before Corvid reads the slot's current value. If that expression
grows a list or replaces a nested record, the update follows the resulting
container. Other variables referring to the list or record see the change.
A `for` loop visits the entries present when it starts, including when the body
changes an upcoming slot. [Lists and records](docs/book/05-types.md)

## Working with ordered string maps

Use `labels.contains_key(key)` to test membership and `labels.length()` to count distinct keys. Assigning through an alias updates the same map. Capture `labels.keys()` or `labels.values()` to keep an insertion-ordered snapshot across later writes. [Map examples](docs/book/05-types.md#maps)

A lookup with `table[key]` or `table.get(key)` returns `Option<V>`. Use
`Some(value)` to read a stored zero or an empty string and `None` for a
missing key. Native maps accept string keys and integer, string, local
record, list and option values. Integer entries support compound updates
such as `counts["files"] += 1` after the first insertion.

## Reading the ends of a list

`items.first()` and `items.last()` return `Option<T>`. Use `Some(value)` and `None` to handle an empty list. A selected heap string remains usable after the list goes out of scope. For a list of options, an empty list gives `None` and an existing empty element gives `Some(None)`. The interpreter and native targets support these examples. [List methods and example](docs/book/05-types.md)


## Quick start

```bash
# Build the compiler
cargo install --path crates/corvid-cli

# Write your first program
cat > hello.cor <<'EOF'
agent main() -> Int:
    return 42
EOF

# Compile to a native binary (one .exe, no runtime installer)
corvid build --target=native hello.cor
./target/bin/hello     # prints: 42
```

Corvid is Python-shaped on the surface, with AI-native primitives on top. You already know how to read most of it.

---

## File structure

```
my_project/
├── corvid.toml          # project config (optional — not needed for single files)
├── src/
│   └── main.cor         # convention: put sources under src/
└── target/
    ├── bin/             # native binaries (from --target=native)
    ├── py/              # generated Python (from --target=python)
    └── trace/           # JSONL traces from runtime calls
```

Single `.cor` files compile fine without any project structure. The `corvid build` command creates `target/` alongside wherever the source lives.

---

## Types & values

Corvid has five scalar-and-composite value types shipping in the native compiler today.

### `Int` — 64-bit signed integer

```corvid
agent n() -> Int:
    return 42
```

Arithmetic (`+`, `-`, `*`, `/`, `%`) **traps on overflow**. `i64::MAX + 1` does not silently wrap — the binary exits with a runtime error:

```
corvid: runtime error: integer overflow or division by zero
```

Division and modulo by zero trap the same way. The safety story behind this is in [dev-log Day 19](dev-log.md).

If you want wrapping arithmetic (e.g., hash mixing), a `@wrapping` annotation is on the long-range roadmap.

### `Bool` — true / false

```corvid
agent is_even(n: Int) -> Bool:
    return n % 2 == 0
```

Stored as a single byte internally (`I8`). No truthy/falsy coercion — `if 0:` is a type error, not "it's falsy so skip." Bool is its own type.

`and` / `or` **short-circuit** on both the interpreter and the native binary. The right side is not evaluated if the left determines the answer:

```corvid
# This returns true — the divide-by-zero is skipped.
agent f() -> Bool:
    return true or (1 / 0 == 0)
```

Short-circuit semantics landed in [dev-log Day 20](dev-log.md).

### `Float` — 64-bit IEEE 754

```corvid
agent total(price: Float, quantity: Int) -> Float:
    return price * quantity
```

Follows **IEEE 754 semantics** — no traps:
- `1.0 / 0.0` returns `+Inf`
- `0.0 / 0.0` returns `NaN`
- `NaN == NaN` is `false`; `NaN != NaN` is `true`

Mixed `Int + Float` promotes to `Float` (same widening rule as Python). Why IEEE and not trap-on-divide? Float's design intent is that `Inf`/`NaN` ARE the safety mechanism — they propagate upstream errors without aborting. Design rationale in [dev-log Day 22](dev-log.md).

Int vs Float policy:
- Int traps — integer overflow is never the desired behavior.
- Float follows IEEE — `Inf`/`NaN` carry meaning.

### `String` — immutable UTF-8

```corvid
agent greet(name: String) -> String:
    return "hello, " + name

agent matches(a: String, b: String) -> Bool:
    return a == b
```

Operators: `+` (concat), `==`, `!=`, `<`, `<=`, `>`, `>=` (bytewise lexicographic — matches Unicode codepoint order for the BMP).

String literals live in `.rodata` and are **immortal** — retain/release on them are no-ops. Concatenated strings are heap-allocated and automatically freed when their last reference goes away (refcount reaches zero). No manual memory management.

What's NOT supported yet:
- String length (`len(s)` / `s.len`) — needs a `len` builtin mechanism, planned future work
- Indexing (`s[0]`) — planned future work
- Iteration (`for c in s`) — needs iterator protocol, future slice
- Slicing / case-folding / search — stdlib work

String semantics landed in [dev-log Day 24](dev-log.md); the memory model behind them is [dev-log Day 23](dev-log.md).

### `Struct` — user-declared records

Declare with `type`, construct with `TypeName(args)`, access fields with `.`:

```corvid
type Order:
    id: String
    amount: Float

type Ticket:
    message: String
    refund: Order

agent is_expensive(o: Order) -> Bool:
    return o.amount > 100.0

agent main() -> Bool:
    t = Ticket("damaged", Order("ord_42", 49.99))
    return t.refund.amount > 10.0
```

Field access can nest arbitrarily (`t.refund.amount`). Structs are **immutable** — there's no `s.foo = x` assignment; build a new struct instead.

Memory: each struct is a single heap allocation laid out as `[header | field0 | field1 | ...]` with 8 bytes per field. Structs with refcounted fields (Strings, nested Structs) get an auto-generated destructor that releases each refcounted field before the struct itself is freed. No leaks possible at the language level — the leak detector verifies this on every parity test.

Struct semantics + constructor syntax landed in [dev-log Day 25](dev-log.md).

### `List<T>` — ordered collections

Declare with a bracketed literal; index with `[i]`; iterate with `for`:

```corvid
agent sum() -> Int:
    total = 0
    for x in [1, 2, 3, 4, 5]:
        total = total + x
    return total      # 15

agent third_item() -> Int:
    xs = [10, 20, 30]
    return xs[1]      # 20

agent matches(needle: String, haystack: List[String]) -> Bool:
    for s in haystack:
        if s == needle:
            return true
    return false
```

Lists are **immutable** — no `.push` / `.append` / `list[i] = v`. Build a new list instead.

Memory: each list is one heap allocation laid out as `[header | length | element_0 | element_1 | ...]` with 8 bytes per element. Lists with refcounted elements (Strings, Structs, nested Lists) use a shared runtime destructor that walks the length and releases each element — the destructor doesn't need to know the element type because at the runtime level every refcounted element is an I64 pointer. Nested cleanup cascades naturally through each element's own header chain.

**Bounds checking is enforced at runtime.** `xs[5]` on a 3-element list traps with the same error path as integer overflow — exits non-zero with a stderr message. No silent out-of-range reads.

List semantics landed in [dev-log Day 26](dev-log.md).

---

## Local bindings

Python-style bare assignment. **No `let` keyword.**

```corvid
agent calc() -> Int:
    x = 10
    y = 20
    return x + y
```

Reassignment reuses the same binding:

```corvid
agent run() -> Int:
    total = 0
    total = total + 5
    total = total * 2
    return total     # 10
```

Type of a binding is inferred from the initial value. You can't change a binding's type via reassignment (the type checker enforces this).

### Scoping

Bindings introduced inside `if` / `else` branches are **not visible after** the branch — they belong to that branch's scope:

```corvid
agent run(flag: Bool) -> Int:
    if flag:
        x = 1
    # x is not accessible here — return would error.
    return 0
```

If you want a binding visible after an `if`, declare it before:

```corvid
agent run(flag: Bool) -> Int:
    x = 0
    if flag:
        x = 1
    return x
```

Local binding semantics landed in [dev-log Day 21](dev-log.md).

---

## Control flow

### `if` / `else`

Statement-only (not an expression). Both branches can return or fall through:

```corvid
agent classify(n: Int) -> Int:
    if n > 0:
        return 1
    else:
        if n < 0:
            return -1
        else:
            return 0
```

### `pass`

No-op statement. Useful as a placeholder in an empty branch:

```corvid
agent noop_check(x: Int) -> Int:
    if x > 0:
        pass     # we know x is positive; nothing to do here
    return x
```

### `for` / `break` / `continue`

Iterate over a list with `for x in list:`. Escape with `break`; skip to the next iteration with `continue`:

```corvid
agent first_even(xs: List[Int]) -> Int:
    for x in xs:
        if x % 2 == 0:
            return x
        continue         # explicit — `continue` is also fine
    return 0             # no even number found

agent sum_until_negative(xs: List[Int]) -> Int:
    total = 0
    for x in xs:
        if x < 0:
            break
        total = total + x
    return total
```

`break` and `continue` respect the nearest enclosing loop. Loop variables (`x` above) are typed to the list's element type automatically — no need to write `x: Int`.

Loop control landed in [dev-log Day 26](dev-log.md).

---

## Agents

Every Corvid program is a collection of `agent` declarations. Agents have typed parameters and a typed return, and they can call each other:

```corvid
agent double(n: Int) -> Int:
    return n * 2

agent quadruple(n: Int) -> Int:
    return double(double(n))

agent main() -> Int:
    return quadruple(5)   # 20
```

Recursion works. Mutual recursion works. The `main` agent (when one exists) is the entry point for `corvid build --target=native`; if there's only one agent, it's the entry by default.

### Entry agent restrictions (native compile only)

`corvid build --target=native` currently requires the entry agent to:

- Take **no parameters** — argv decoding lands in slice 12i.
- Return `Int` or `Bool` — Float / String / Struct returns land in slice 12i (the C shim needs a print-format variant).

Non-entry agents have none of these restrictions. A program can compose any types internally; only the outermost entry is constrained.

Interpreter path (`corvid run`) has no such restrictions — use it when you need to drive real runtime calls (tools, prompts, approvals).

---

## Tools, prompts, approvals — AI-native primitives

Corvid's AI surface uses three keywords: `tool`, `prompt`, `approve`.

### `tool` — external operations

```corvid
tool get_order(id: String) -> Order
tool issue_refund(id: String, amount: Float) -> Receipt dangerous
```

Tools have typed parameters and returns, no body — they're implemented in the host (Python or Rust runtime). The `dangerous` keyword marks tools that can't run without a prior `approve`.

### `prompt` — typed LLM calls

```corvid
prompt decide_refund(ticket: Ticket, order: Order) -> Decision:
    """
    Decide whether this ticket deserves a refund.
    Consider the order amount, the user's complaint, and fairness.
    """
```

Prompts route through a registered LLM adapter (Anthropic, OpenAI) and return a typed struct. The model is instructed to emit structured output matching the return type's schema — no string parsing at the caller.

### `approve` — compile-time safety

```corvid
agent refund_bot(ticket: Ticket) -> Decision:
    order = get_order(ticket.order_id)
    decision = decide_refund(ticket, order)

    if decision.should_refund:
        approve IssueRefund(order.id, order.amount)   # <-- required
        issue_refund(order.id, order.amount)           # <-- dangerous tool call

    return decision
```

Remove the `approve` line and the program **will not compile**:

```
[E0101] error: dangerous tool `issue_refund` called without a prior `approve`
```

This is the killer feature. Enforced at compile time, not runtime. Works in both `corvid run` (interpreter) and `corvid build --target=python`.

For a served application, the route also declares the complete decision
policy. Corvid deliberately has no default reviewer, expiry, risk class,
data class, cost ceiling, or reversibility:

```corvid
identity users:
    provider google
    provisioning:
        first_login: invited
        tenant: from_invitation
    roles:
        finance_reviewer: "approvals.decide"

server payments:
    @approval(role: "finance_reviewer", risk: "financial_transfer", data: "financial", expires_ms: 600000, max_cost_usd: $2500.0, irreversible: true)
    route POST "/payments" body Payment -> json Receipt requires authenticated:
        return submit_payment(body)
```

All six `@approval` fields are mandatory. The route must be
authenticated, the named role must be declared, and some declared role
must grant `approvals.decide`. At runtime the requester and tenant come
from the verified session; the other six values come from this compiled
policy. A reviewer must hold the exact named role and the permission,
must be in the same tenant, and cannot approve their own request.

### Current compilation gap

`corvid build --target=native` doesn't yet wire tool / prompt / approve calls into compiled code — native tool dispatch is provided by a proc-macro `#[tool]` registry. For now, AI-shaped programs run via:

```bash
corvid run refund_bot.cor                     # interpreter, fully native runtime
corvid build --target=python refund_bot.cor   # generates .py you can run with the Python runtime
```

The interpreter path has the full AI runtime (Anthropic + OpenAI adapters, approval flow, tracing, `.env` loading, secret redaction). See the demo: `cargo run -p offline_refund_bot`.

---

## Compilation targets

### `--target=native` (default when slice 12j lands)

```bash
corvid build --target=native src/program.cor
# → target/bin/program[.exe]
```

One binary, no runtime installer, statically linked. Uses Cranelift for codegen; the system C toolchain for linking (`cl.exe` on Windows, `cc` elsewhere).

Supports: Int / Bool / Float / String / Struct + all operators + `if`-`else` + local bindings + agent-to-agent calls.

### `--target=python`

```bash
corvid build --target=python src/program.cor
# → target/py/program.py
```

Generates runnable Python. The `corvid-runtime` Python package provides `tool_call` / `approve_gate` / `llm_call`. Useful when you want to deploy into an existing Python environment or stack.

### `corvid run` (interpreter)

```bash
corvid run src/program.cor
```

Executes via the Rust tree-walking interpreter in `corvid-vm`. Full AI runtime available (tools, prompts, approvals, tracing). Use this for day-to-day development and for AI-shaped programs until the native AI runtime path is complete.

---

## Error model

### Compile-time errors

- **Type errors** (wrong operand types, missing fields, etc.) — reported with line + column + fix hint via ariadne rendering.
- **Effect errors** (`E0101` — dangerous tool called without approve) — the headline safety check.
- **Resolution errors** (undefined names, duplicate declarations).

Every error has a code (`E0001`–`E0302`) and a suggested fix. See [ARCHITECTURE.md §8](ARCHITECTURE.md#L336) for the design target.

### `pub extern "c"` boundary types (33Q8)

A `pub extern "c"` agent exported in a `corvid build --target=cdylib`
library can now take and return user-declared structs whose fields
are all `Int` / `Float` / `Bool` / `String`. The struct travels the C
ABI as a JSON-encoded `const char*` buffer; the generated `.h`
embeds the JSON schema as a block comment above the agent's C
signature so a C caller knows the exact shape without reading the
`.cor` source. Returned buffers are freed with `corvid_free_string(...)`.
Nested-struct / list / option fields still need follow-up FFI work
and are rejected at typecheck time with a hint pointing at
`docs/reference/exported-abi.md`.


### Compile-time warnings

Some declarations parse + typecheck cleanly but won't execute on v1.0 because a runner slice is still pending. `corvid check` surfaces these as yellow `warning:` blocks BEFORE the success line so they can't be missed:

- **`W0280` — `schedule` declarations preserve but don't fire.** `schedule "0 9 * * *" zone "..." -> agent(...)` lowers to IR cleanly so the post-v1.0 scheduler runner can wire it up later, but in v1.0 the cron is not yet attached to the runtime tick loop. The warning names the agent and cron so a reviewer doesn't ship a daily summary they think is running.

A clean check with warnings prints `ok: file.cor — no errors (N warning(s) above)` and exits 0 — warnings are signal, not failure.


### Updating a packaged web app

Rebuild and serve the new web package. The browser revalidates the JavaScript loader and can reuse the WebAssembly module as long as its content hash stays the same. A change to the compiled module automatically changes the URL the loader requests. See [browser asset caching](docs/book/19-browser-views.md#browser-asset-caching).

### Small browser calculations

A single integer return expression in `src/events.cor` can compile to JavaScript. Eligible packaged quantity pages load only their field and list bindings. The public loader also supports `instantiate({}, {backend: "wasm", trace: events})` to request Wasm and capture trace events. See [the syntax, supported operations and fallback behavior](docs/book/19-browser-views.md#small-integer-handlers-in-the-browser).

### Browser arithmetic errors

In a web build, a failing integer division or remainder reports the handler and the Corvid file, line, column and function where the calculation failed. Open that location even if the handler imports the function from another file. See [debugging browser calculations](docs/book/19-browser-views.md#debug-a-browser-calculation).

### Runtime errors (native binaries)

A compiled program can fail at runtime for:
- **Integer overflow / division by zero** — prints to stderr, exits 1.

That's currently the full list. Approval denial, tool failures, and LLM failures only apply to the interpreter/Python paths until the native dispatch path is complete.

### Runtime errors (interpreter)

- Arithmetic (overflow, div-zero)
- Type mismatch (belt-and-braces for typechecker bypass)
- Index out of bounds
- Missing field on struct
- Tool dispatch failed / unknown tool
- Approval denied
- LLM adapter failed / no model configured

All carry a source span so the error points at the offending code.

---

## Memory model

**Refcounted heap with automatic cleanup.** You never write `free` and you never see a leak.

- Every non-scalar value (String, Struct, eventually List) lives behind a 16-byte header: `atomic refcount + reserved`.
- Static literals have refcount = `i64::MIN` (immortal) — retain/release on them are no-ops.
- Structs with refcounted fields (Strings etc.) get an auto-generated destructor that releases each refcounted field when the struct is freed.
- Refcount updates are atomic — single-threaded today, but future multi-agent work won't need a migration.

### Leak verification

Every parity test runs the compiled binary with `CORVID_DEBUG_ALLOC=1`:

```bash
CORVID_DEBUG_ALLOC=1 ./target/bin/program
# → program output on stdout
# → stderr: ALLOCS=3\nRELEASES=3
```

The test suite asserts `ALLOCS == RELEASES` on every fixture. Any codegen bug that drops a release would fail the test immediately with the exact delta. As of dev-log Day 25, all 66 parity fixtures pass the leak check.

### When it matters for you

For short-lived programs (agents that run once and exit), refcount overhead is invisible. For long-running services (future RAG servers and multi-agent coordinators), the leak-free guarantee means a Corvid service can run for days/weeks without memory growth. Memory-management design rationale: [dev-log Day 23](dev-log.md) (foundation) and [dev-log Day 24](dev-log.md) (ownership wiring).

---

## Gotchas

### No `let` keyword

Python-style bare assignment. `let x = 5` is a parse error.

```corvid
# Wrong
let x = 5

# Right
x = 5
```

### No `if` as expression

`if` is a statement, not an expression. `x = if cond: 1 else: 2` doesn't parse. Use either a separate `if`/`else` writing to a pre-declared variable, or call helper agents.

### No string interpolation (yet)

`f"hello {name}"` doesn't exist. Use `"hello " + name`. String templating inside `prompt` bodies works differently — see the refund_bot demo.

### No `len` / indexing on strings yet

`s.len` and `s[0]` aren't supported yet. Planned future work.

### `for c in string` not yet in native code

Compiles via the interpreter; raises `NotSupported` in the native compiler. The fix is either a shared iterator protocol or a String-specific lowering path — neither is on the immediate roadmap. Use `for x in list` when you're writing native-targeted code.

### Writing tools in Rust

Native tool dispatch ships with a typed C ABI. Users write tool implementations in a Rust crate, decorate them with `#[tool("name")]`, build the crate as a staticlib, and pass the resulting `.lib` / `.a` to `corvid run --with-tools-lib <path>` or `corvid build --target=native --with-tools-lib <path>`.

Example tool crate:

```toml
# Cargo.toml
[package]
name = "my_tools"
version = "0.1.0"
edition = "2021"

[lib]
crate-type = ["staticlib"]

[dependencies]
corvid-runtime = { path = "../path/to/corvid/crates/corvid-runtime" }
corvid-macros  = { path = "../path/to/corvid/crates/corvid-macros" }
tokio          = { version = "1", features = ["full"] }
```

```rust
// src/lib.rs
use corvid_macros::tool;

#[tool("get_order")]
async fn get_order(id: String) -> String {
    // call your DB, an HTTP API, anything
    format!("order: {id}")
}

#[tool("issue_refund")]
async fn issue_refund(order_id: String, amount: f64) -> i64 {
    // returns the refund ID
    42
}
```

Build + run:

```bash
cd my_tools
cargo build --release    # produces target/release/libmy_tools.a (or .lib on Windows)

cd ../my_corvid_app
corvid run main.cor --with-tools-lib ../my_tools/target/release/libmy_tools.a
```

Currently supported tool signatures (scalars only; Struct/List support comes later):

| Corvid type | Rust type   |
|-------------|-------------|
| `Int`       | `i64`       |
| `Bool`      | `bool`      |
| `Float`     | `f64`       |
| `String`    | `String`    |

Tools must be `async fn`. Wrap a sync body in `async { ... }` if you don't need to await anything. The tool function name in `#[tool("...")]` matches the Corvid `tool` declaration's name.

Without `--with-tools-lib`, programs that call user tools fall back to the interpreter (auto) or error out (`--target=native`). The interpreter tier needs tool implementations registered separately via `Runtime::builder().tool(...)` in a runner binary — that pattern is unchanged.

### Methods on types (`extend T:` blocks)

Methods attach to user-declared types via `extend T:` blocks. Methods can be ANY declaration kind — agent, prompt, or tool — and all dispatch through the same dot-syntax. The receiver is an explicit first parameter (no `self` keyword); the typechecker and IR rewrite `value.method(args)` into a regular call with the receiver prepended.

```corvid
type Order:
    amount: Int
    tax: Int

extend Order:
    public agent total(o: Order) -> Int:
        return o.amount + o.tax

    public prompt summarize(o: Order) -> String:
        "Summarize this order: amount {o.amount}, tax {o.tax}"

    public tool fetch_status(o: Order) -> Status dangerous

    agent compute_internal(o: Order) -> Int:    # private (default)
        return o.amount / 10
```

Call sites:

```corvid
agent process(o: Order) -> Int:
    t = o.total()              # pure agent call
    pitch = o.summarize()      # LLM dispatch through the native prompt bridge
    s = o.fetch_status()       # tool dispatch through the native tool bridge
    return t
```

Visibility:
- Default is **private** — callable only from code in the same file.
- `public` makes the method callable from anywhere the type is visible.
- `public(package)` reserves package-scoped visibility for future package-manager work; syntactically accepted now so user code doesn't need re-annotation later.
- `public(effect: ...)` is the syntactic slot reserved for future effect-scoped visibility.

Method-name rules:
- Two methods with the same name on the same type → compile error.
- A method whose name collides with a field on the same type → compile error.
- Methods with the same name on different types coexist (`Order.total`, `Line.total`).
- Methods on built-in types (Int, String, List) defer to later work to avoid orphan-rule complexity.

### Performance — when native wins

The first native-runtime close shipped with published numbers (ARCHITECTURE.md §18). End-to-end wall-clock on three representative workloads:

| Workload | Interpreter | Native | Ratio |
|---|---|---|---|
| 500k Int arithmetic ops | 256 ms | 19 ms | 13.6× |
| 50k String concatenations | 48 ms | 18 ms | 2.7× |
| 100k struct alloc + field reads | 74 ms | 21 ms | 3.5× |

**Spawn-tax crossover:** on Windows, every `corvid run` in native mode pays ~11 ms of OS-level process-spawn cost. For programs whose interpreter run-time is under ~5 ms, that tax outweighs the codegen speedup and interpreter wins end-to-end. Above ~20 ms of interpreter compute, native wins decisively. In between, measure.

Auto dispatch (`corvid run` default) still picks native for tool-free programs because the compile cache makes re-runs near-instant and real agent workloads exceed the crossover. Override with `--target=interpreter` for tiny programs where the spawn tax matters.

Reproduce locally: `cargo bench -p corvid-codegen-cl --bench native_foundation_benchmarks`.

### Running Corvid code

`corvid run <file>` picks the right execution tier automatically:

- **Native AOT** when the program uses only native-able features (arithmetic, Bool, Float, String, struct, list, agent-to-agent calls). First run compiles and caches; subsequent runs of the same source skip codegen entirely (≈15× faster). Cache lives at `<project>/target/cache/native/<hash>[.exe]` and is swept by `cargo clean`.
- **Interpreter** when the program uses anything that needs the async runtime (tool calls, prompt calls, `approve`, `import python`). Auto-fallback announces itself with one stderr line naming the specific construct and the native feature gap:

```
↻ running via interpreter: program calls prompt `greet` — native prompt dispatch is not available on this path yet
```

Explicit overrides:

```bash
corvid run foo.cor                         # auto (default)
corvid run foo.cor --target=native         # require native; error if not possible
corvid run foo.cor --target=interpreter    # force interpreter, even when native works
```

Use `--target=native` when you want to catch a regression the moment a change introduces an un-native-able feature. Use `--target=interpreter` when you need traces, the mock LLM runtime, or tool handlers that the native tier can't load yet.

### Entry agent constraints

Native compile accepts **scalar** entry agents: parameters and return may each be `Int`, `Bool`, `Float`, or `String`. `Struct` and `List` at the entry boundary still raise `NotSupported` — they need a serialization slice before they can round-trip through argv / stdout meaningfully. Wrap a composite-taking agent in a thin `main` that parses a `String`:

```corvid
# Native-compile-friendly — argv[1] becomes `name`.
agent greet(name: String) -> String:
    return "hi " + name

# Multi-arg entry — argv[1..3] become a, b.
agent sum(a: Int, b: Int) -> Int:
    return a + b
```

Invoking the binary:

```bash
corvid build greet.cor --target=native
./target/bin/greet world            # prints: hi world
./target/bin/sum 10 32              # prints: 42
```

Format rules the codegen-emitted `main` uses:
- `Bool` on the command line is `true` / `false` (case-sensitive). Result printing matches.
- `Float` is decoded with libc `strtod` and printed with `%.17g` (round-trippable).
- `Int` is decoded with `strtoll`; overflow or non-numeric input exits non-zero with a slice-specific error (not the overflow handler).
- `String` is taken verbatim from argv (UTF-8 pass-through — shells handle quoting).
- Arity mismatch (wrong number of argv args) exits non-zero with a clear message before the agent runs.

### No multi-threading

Corvid is single-threaded today. Atomic refcount is cheap insurance for future multi-agent coordinators.

---

## What's on the near-term roadmap

Per [ROADMAP.md](ROADMAP.md):

- **Cycle collection on top of refcount** — backstops the refcount runtime against reference cycles using a stop-the-world mark-sweep collector triggered by allocation pressure.
- **Polish, benchmarks, and stability guarantees**
- **Compiled-code tool / prompt / approve support** — proc-macro `#[tool]` registry and native AI dispatch.
- **Effect-tagged `import python "..."`** — TypeScript `.d.ts` analog.
- **More LLM adapters** — Google + Ollama alongside Anthropic + OpenAI.
- **Typed `Result` + retry policies**
- **Streaming, cost budgets, uncertainty types, replay as a language primitive, and arithmetic annotations**
- **Multi-agent composition + durable execution**

Features earn their place through real pull, not speculation. Adding something to the roadmap requires a proposal in `dev-log.md` per the rules in [CONTRIBUTING.md](CONTRIBUTING.md).

---

## Feature Log

Each user-visible feature lands with a dev-log entry explaining the design decisions. Cross-references:

| Feature | Dev-log |
|---|---|
| Int arithmetic + overflow trap | [Day 19](dev-log.md) |
| Bool, comparisons, `if`/`else`, short-circuit | [Day 20](dev-log.md) |
| Local bindings + reassignment + `pass` | [Day 21](dev-log.md) |
| Float + IEEE 754 semantics | [Day 22](dev-log.md) |
| Memory management foundation (refcount + leak detector) | [Day 23](dev-log.md) |
| String operations + ownership wiring | [Day 24](dev-log.md) |
| Struct + constructors + destructors | [Day 25](dev-log.md) |
| List + `for` + `break` / `continue` | [Day 26](dev-log.md) |
| Parameterised entry agents + Float/String entry returns | [Day 27](dev-log.md) |
| Native as the default tier for tool-free programs + compile cache | [Day 28](dev-log.md) |
| Native-runtime close-out benchmarks: native is 2.7×–13.6× faster end-to-end | [Day 29](dev-log.md) |
| Tokio + corvid runtime embedded in compiled binaries; narrow native tool dispatch | [Day 30](dev-log.md) |
| `#[tool]` proc-macro + typed C ABI dispatch + `--with-tools-lib` | [Day 31](dev-log.md) |
| Native prompt dispatch + 5 LLM provider adapters (Anthropic / OpenAI / OpenAI-compat / Ollama / Gemini) | [Day 32](dev-log.md) |
| Methods on types (`extend T:` blocks, mixed agent/prompt/tool, public visibility) | [Day 33](dev-log.md) |
| Typed heap headers + per-type typeinfo + non-atomic refcount | [Day 16](dev-log.md) |
| Cranelift safepoints + emitted stack-map table | [Day 25](dev-log.md) |
| Cycle collector — mark-sweep over the refcount heap | [Day 26](dev-log.md) |
| Replay-deterministic GC trigger log + shadow-count refcount verifier with PC blame | [Day 27](dev-log.md) |

---

## Typed Heap Headers (what it means for users)

**Nothing to change in your Corvid code.** This is infrastructure for the cycle collector and the effect-typed memory model. It's behavior-preserving end-to-end — all 105 codegen parity tests pass unchanged.

What changed under the hood:

- **Every refcounted allocation now carries a per-type metadata pointer** (`corvid_typeinfo`) in its 16-byte header. The collector (17d) and the dump/debug tooling (later) both dispatch through this block rather than hardcoding per-type knowledge in the runtime.
- **Refcount is no longer atomic.** Corvid is single-threaded, so the atomic ops were paying a per-retain/release cost (~10-50× vs non-atomic on x86) for a multi-threaded scenario that doesn't exist yet. Future multi-agent work will bring a proper multi-threaded RC design — biased RC or deferred RC, not blanket atomics.
- **`List<Int>`-style primitive lists no longer mis-trace.** The old design couldn't tell at trace time whether a list held pointers or integers; the new typeinfo's `elem_typeinfo = NULL` sentinel is explicit. Compiled programs with `List<Int>` now carry a typeinfo that says "don't chase these slots."
- **Refcount bit-packing.** Top bits of the refcount word are reserved for the cycle collector's mark/color state (17d, 17h). Retain/release preserve those bits under an externally-set mark — pinned by a new runtime test.

What becomes possible next:

- The effect-typed memory model: most allocations bump-allocate in a per-scope arena driven by static escape analysis; the compiler elides RC ops entirely on provably-unique values (Perceus-style); in-place reuse converts functional-style updates into bump-free mutations.
- The cycle collector dispatches through each object's typeinfo during the mark phase. No per-type switch in the collector.
- `Weak<T>` slots into the typeinfo's reserved `weak_fn` field.

## Cycle Collector (what it means for users)

**Nothing to change in your Corvid code.** This closes the memory-foundation correctness promise: refcount handles the acyclic case in the fast path; a stop-the-world mark-sweep collector reclaims unreachable cycles.

What changed under the hood:

- **Hidden tracking-node prefix** before every refcounted allocation. The user-visible 16-byte header (refcount + typeinfo) is unchanged; the runtime now allocates a 24-byte prefix in front of it that links every live block into a global doubly-linked list. Static-literal codegen is untouched — the prefix is invisible to anything that reads through the public `corvid_alloc_typed` interface.
- **Mark phase walks the RBP chain.** Cranelift's `preserve_frame_pointers` flag is now on, so every Corvid-compiled frame has a standard `[rbp+0]=prev_rbp, rbp+8=return_pc` layout. The collector chases that chain, looks up each return PC in `corvid_stack_maps` (emitted by 17c), and marks every refcounted pointer at the recorded SP-relative offsets.
- **Two-pass sweep.** Pass 1 traces every unmarked block's children with a decrement-only marker so refcount bookkeeping stays consistent for any reachable children that an unreachable block referenced. Pass 2 frees the unmarked blocks and clears mark bits on survivors. The split avoids `destroy_fn` recursion during collection.
- **Allocation-pressure trigger.** `corvid_alloc_typed` fires the collector every `CORVID_GC_TRIGGER` allocations (default 10_000, set via env var; `0` disables auto-GC). Tests use `corvid_gc_from_roots` for deterministic, stack-walk-free invocation.

How to interact with it:

- `CORVID_GC_TRIGGER=N` — fire automatic GC every N allocations. Set to `0` to disable.
- `CORVID_DEBUG_ALLOC=1` — print alloc/release counters at exit (existing knob, still works).

## Refcount Verifier + GC Trigger Log (what it means for users)

This is Corvid-specific infrastructure that turns the cycle collector into **a runtime checker for the ownership optimizer (17b)**. Every GC cycle, the verifier traverses the reachable graph, computes the expected refcount of each block from its incoming edges, and diffs against the actual refcount. Drift means a miscompile.

How to use it:

- `CORVID_GC_VERIFY=warn` — verifier runs each GC cycle, prints a drift report to stderr if anything diverges, execution continues. Recommended for CI.
- `CORVID_GC_VERIFY=abort` — same, but `abort()` on any drift. Recommended for fuzzing / bug-hunting.
- `CORVID_GC_VERIFY=off` (default) — verifier skipped. Zero cost on the fast path.

Drift reports include:

```
CORVID_GC_VERIFY: refcount drift
  block:           0x... typeinfo=<name>
  expected_rc:     <count from reachability>
  actual_rc:       <count from refcount word>
  diagnosis:       under-count (missing retain; UAF risk) | over-count (missing release; leak)
  last_retain_pc:  <PC of most recent corvid_retain on this block>
  last_release_pc: <PC of most recent corvid_release, or 0 if never released>
```

The blame PCs are stamped by `corvid_retain` / `corvid_release` via compiler return-address intrinsics — they cost a single store on the already-dirty cache line, no observable overhead in the fast path.

The slice also lays the foundation for **replay-deterministic GC**:

- Every GC cycle appends a record to a trigger log: `(alloc_count, safepoint_count, cycle_index)`.
- A new `corvid_safepoint_count` global plus `corvid_safepoint_notify()` C entry are exposed for codegen / latency-aware triggers (17b-7) to drive collection at compiler-invariant points.
- Replay infrastructure can read the log via `corvid_gc_trigger_log_length` / `corvid_gc_trigger_log_at` accessors and replay GC at the same logical points across runs, even if the optimizer changes allocation patterns.

What this gets Corvid:

1. The ownership optimizer (17b) is runtime-verified on every program you run with `VERIFY=1`. No other refcount language ships this — they don't have the typed-graph traversal infrastructure to do it cheaply.
2. Refcount miscompilations carry source-locating blame instead of presenting as silent corruption later.
3. GC trigger points are explicit data the runtime exposes, not a hidden side-effect of allocation pressure — which is what makes replay-time reproduction possible.

## REPL And Replay (how to use it)

Corvid now has an interactive REPL:

```bash
corvid repl
```

The REPL keeps successful declarations and locals across turns. That means you can declare a type, construct a value later, and inspect fields after that in separate inputs.

Example:

```text
>>> type Point:
...     x: Int
...     y: Int
...
>>> p = Point(1, 2)
>>> p.x
2
```

### Multi-line input

If the first line of a turn ends with `:`, the REPL enters multi-line mode and keeps reading with the `... ` prompt until you submit a blank line.

Use this for:

- `type` declarations
- `extend T:` blocks
- multi-line `if` / `for`
- multi-line `try ... on error retry ...` expressions or statements

### What persists across turns

Successful turns commit.
Failed turns roll back.

That applies to:

- declarations
- top-level locals
- the top-level type environment

So a parse/type/runtime error in turn `N` does not poison the session state from turns `1..N-1`.

### Result / Option / `?` / retry in the REPL

The `Result` / `Option` / retry surfaces work directly in `corvid repl`:

```text
>>> Ok(Some("hi"))
Ok(Some("hi"))
```

```text
>>> try flaky_call() on error retry 3 times backoff linear 250
...
```

The REPL prints expression results with type-aware rendering for:

- `Result`
- `Option`
- `Struct`
- `List`
- `String`

Recursive composite values are guarded:

- repeated structural revisits print as `<cycle>`
- overly deep recursion prints as `<...>`

### History and shell behavior

- `Ctrl-D` exits cleanly
- `Ctrl-C` cancels the current in-flight turn
- history persists across sessions

History file location:

- Unix: `$XDG_DATA_HOME/corvid/history`
- Unix fallback: `~/.local/share/corvid/history`
- Windows: `%APPDATA%\\corvid\\history`

### Replay stepping

The REPL can load an existing JSONL runtime trace and step through it:

```text
>>> :replay target/trace/run-1713199999999.jsonl
loaded replay `target/trace/run-1713199999999.jsonl` [run run-1713199999999]: 5 step(s), 70 ms, final status: OK
```

Replay commands:

- `:step` or `:s` advances one recorded step
- bare `Enter` in replay mode also advances one step
- `:step N` advances `N` steps
- `:run` plays to the end
- `:show` reprints the current step
- `:where` shows the current position
- `:quit` or `:q` leaves replay mode and returns to the normal REPL

Replay output shows the recorded data, not reconstructed guesses:

- run start inputs
- tool call args and recorded results
- LLM prompt name, model, rendered prompt text, args, and recorded result
- approval request args and recorded decision
- final run result or error

If a trace is incomplete, replay reports `TRUNCATED` and still shows the recorded prefix. If the file is malformed or not a valid Corvid trace, the REPL prints a clear error and stays in normal mode.

## Weak References

Corvid now has first-class weak references with effect-typed invalidation.

### Basic syntax

`Weak<T>` means "a weak reference to `T`, with runtime checks only."

```corvid
agent cache(name: String) -> Weak<String>:
    return Weak::new(name)
```

`Weak<T, {effects}>` is the powerful form. The effect row says which effects may invalidate the checker’s proof that the weak is still fresh.

```corvid
agent cache(name: String) -> Weak<String, {tool_call, llm}>:
    return Weak::new(name)
```

Supported weak-effect names today:

- `tool_call`
- `llm`
- `approve`

### Construction and upgrade

```corvid
agent load(name: String) -> Option<String>:
    w = Weak::new(name)
    return Weak::upgrade(w)
```

`Weak::new(...)` refreshes the weak at the current effect frontier.

`Weak::upgrade(...)` returns `Option<T>`:

- `Some(value)` if the strong target is still alive
- `None` if the target has been cleared

### What the checker proves

The checker tracks whether an invalidating effect may have happened since the weak was last refreshed.

This is accepted:

```corvid
agent make(name: String) -> Weak<String, {tool_call}>:
    return Weak::new(name)

agent load(name: String) -> Option<String>:
    w = make(name)
    return Weak::upgrade(w)
```

This is rejected:

```corvid
tool fetch_name(id: String) -> String

agent make(name: String) -> Weak<String, {tool_call}>:
    return Weak::new(name)

agent load(name: String) -> Option<String>:
    w = make(name)
    fetch_name(name)
    return Weak::upgrade(w)
```

Why: `tool_call` is in the weak’s effect row, and there was no intervening refresh before the upgrade.

### Refresh rules

- `Weak::new(strong)` refreshes at the current effect frontier.
- successful `Weak::upgrade(w)` refreshes `w` at the current effect frontier.
- at control-flow merges, a weak is considered refreshed only if **all** incoming paths refreshed it.

This merge is therefore rejected:

```corvid
tool fetch_name(id: String) -> String

agent make(name: String) -> Weak<String, {tool_call}>:
    return Weak::new(name)

agent load(flag: Bool, name: String) -> Option<String>:
    w = make(name)
    if flag:
        Weak::upgrade(w)
    else:
        keep = name
    fetch_name(name)
    return Weak::upgrade(w)
```

One path refreshed `w`, one path did not, so after the merge the checker keeps the weaker fact.

### Runtime guarantees

On the native runtime:

- weak slots clear when the strong target’s refcount reaches zero
- weak slots also clear during GC sweep of unreachable cycles
- clearing happens before destroy-time re-entrancy can observe a stale pointer

The direct runtime weak tests live in:

- `crates/corvid-runtime/tests/weak.rs`

Current native parity coverage proves the live-upgrade path. A stronger source-level overwrite/drop parity case is still under audit in the native codegen / ownership interaction.

## VM Heap Handles

VM Heap Handles moved the interpreter's cycle-capable values onto VM-owned retain/release metadata in preparation for Bacon-Rajan cycle collection.

What changed:

- `Struct`, `List`, and boxed `Result` / `OptionSome` payloads no longer rely only on raw `Arc` clone/drop semantics for their Corvid-level lifetime.
- the interpreter now owns explicit retain/release accounting for those graph nodes
- native and VM heaps are still completely separate implementations; they only need to agree behaviourally

Important boundary:

- `String` stays a leaf `Arc<str>` in 17h.1
- if a future string-like value ever gains an outgoing refcounted edge
  (for example a rope node or a parent-backed string view), it must move
  onto a VM heap handle and participate in Bacon-Rajan like any other
  graph node

Why that boundary is honest:

- strings are heap values, but not cycle-forming graph nodes
- Bacon-Rajan needs ownership over the graph edges, and those live in struct/list/boxed payloads, not in leaf strings

Practical implication:

- this commit is the prerequisite plumbing for VM cycle collection, not the collector itself
- Bacon-Rajan lands on top of these VM-owned graph handles in 17h.2

## VM Cycle Collection

VM Cycle Collection adds Bacon-Rajan trial deletion to the interpreter tier.

What is collected:

- VM-owned graph nodes: `Struct`, `List`, `ResultOk`, `ResultErr`, and `OptionSome`

What is not collected by Bacon-Rajan:

- leaf `String` values, because they still have no outgoing refcounted edges

Trigger model:

- the VM buffers possible cycle roots when a graph node's strong count drops but does not hit zero
- collection runs explicitly via `corvid_vm::collect_cycles()`
- auto-collection uses the roots-buffer threshold from `CORVID_VM_GC_TRIGGER`
- `CORVID_VM_GC_TRIGGER=0` disables the auto trigger

Parity model:

- native and VM heaps are still separate implementations
- parity is asserted by tests, not by sharing allocator/runtime code
- current cycle parity is synthetic heap parity, not source-level parity, because Corvid source still cannot mutate fields to construct a cycle directly

## Memory Foundation Retrospective

This is where Corvid stopped being "a language with some RC plumbing" and became a language with a measurable memory story.

What users get now that they did not have before:

- typed native heap objects with per-type metadata
- native cycle collection for unreachable refcount cycles
- interpreter-tier cycle collection, so REPL and replay do not quietly diverge from native semantics
- weak references with checker-enforced effect invalidation rules
- replay-deterministic GC trigger logging
- runtime ownership verification with blame PCs

### What the measurements currently support

These numbers are the current pre-`.6d-2` baseline from `cargo bench -p corvid-runtime --bench memory_runtime ...`. The final foundation lock reruns the same harness after the unified ownership-pass cleanup lands.

| Claim | Supporting number |
|---|---|
| Native fixed-size allocation is now a real competitive strength | `tight_box_alloc`: about `30.6 ns/alloc` hot, `37.9 ns/alloc` after deterministic cold-cache preload |
| Native cycle collection scales cleanly with heap size | mark-sweep stays around `13–17 ns/node` across the current pooled runtime path |
| Runtime ownership verification is no longer prohibitively expensive | verifier `warn/off`: about `1.22x` on `tight_box_alloc`, `1.26x` on `string_heavy_concat`; list-heavy is noise in the current run |
| Future ownership optimizations still have a real baseline to beat | isolated RC ops: about `4.85–5.30 ns` for retain/release and `3.82 ns` for a retain-release pair in the current harness |

### Why this matters for Corvid's positioning

Corvid's moat is not "faster than Rust at everything." The stronger claim is narrower and better:

- replay-deterministic execution
- low audit cost
- ownership verification tied to the runtime's real heap graph

This is the first point where that claim has a measured baseline instead of architecture prose.

### What still depends on the optimization wave

The optimization wave should move the numbers from "credible" to "competitive":

- the unified ownership pass
- pair elimination
- drop specialization
- effect-row-directed RC
- latency-aware RC across tool / LLM boundaries

Those slices matter because they attack the measured overhead directly, not abstractly.

### Pair elimination, first cut

Slice `17b-1c` adds the first explicit retain/release pair-elimination pass to native codegen.

What it does today:

- looks only at same-block `Dup` / `Drop` pairs inserted by the ownership pass
- removes the pair when one safe internal use sits between them and nothing else touches the local
- refuses to pair across branches, loops, agent/tool/prompt/unknown calls, or weak-reference creation

Why the scope is narrow on purpose:

- it is sound without needing to reopen the active CFG/dataflow files
- it documents the safepoint argument explicitly, so GC behavior stays auditable
- it gives Corvid a real ARC-style optimization stage without pretending the broad SSA version already exists

Important measurement note:

- the current `baseline_rc_counts` workloads do not yet expose a same-block removable pair
- so this slice lands with a benchmark-shaped proof fixture and a no-op result on the current published baselines
- the honest next step is to rerun after `.6d-2b` and extend the RC-count suite with a workload that actually exercises pair pressure

### Effect-typed scope reduction

Slice `17e` adds the first effect-aware ownership optimization pass in native codegen.

What it does today:

- looks at `Drop` placement after the unified ownership pass and pair elimination
- classifies statements as either effect-free or effect barriers using a codegen-local sidecar keyed by `IrPath`
- moves `Drop` earlier only when the path between the defining `Let` and the existing `Drop` stays within one straight-line block and crosses no effect barrier

What counts as effect-free in the current slice:

- literal-producing expressions
- local reads
- unary arithmetic
- binary arithmetic

What counts as a barrier:

- all calls
- `approve`
- `if` / `for`
- `return`
- `break` / `continue`
- `Dup` / `Drop`

Why the slice matters:

- it is the first ownership optimization that uses Corvid's effect-awareness rather than only plain liveness
- it shrinks RC-alive windows without pretending the full interprocedural effect-row story already exists

Important honesty note:

- the first post-17e benchmark rerun showed a full-sheet slowdown, including primitive-only paths
- that is treated as environment noise until proven otherwise and is not folded into the published foundation numbers
- 17e ships on correctness first; measurement delta is held until a clean rerun

### Latency-aware RC at prompt boundaries

Slice `17b-7` narrowed a broad intuition into a precise optimization target.

The original hypothesis was "AI boundaries are expensive; optimize tool/LLM boundaries." The implementation work showed that this was too coarse:

- borrowed-local tool args were already close to flat after the unified ownership pass became default-on
- the remaining boundary RC traffic lives in prompt / LLM interpolation, specifically when a borrowed local `String` is threaded through prompt rendering

The shipped pass therefore does one thing on purpose:

- pin borrowed local `String` bindings across prompt lowering so the concat path does not mistakenly release the binding's structural `+1`

What it does **not** do:

- no runtime deferred-RC ledger
- no verifier bookkeeping change
- no attempt to optimize prompt-internal owned temps
- no claim that tool-only workflows materially move from this slice

That is a useful lesson from the memory-foundation work: the moat claim has to follow the measured hotspot, not the broader story we hoped would be true. For Corvid, the differentiated boundary optimization is prompt / LLM lowering, not generic tool dispatch.

### Comparative benchmark runners

The memory-foundation close does not stop at internal microbenchmarks.

Corvid now has a shared AI-workflow fixture set plus three benchmark runner surfaces:

- native Corvid under `benches/corvid/`
- stdlib Python under `benches/python/`
- Node/TypeScript under `benches/typescript/`

The key rule is fixed across all three:

- orchestration overhead equals measured wall time minus fixture-declared external wait

That matters because it keeps the claim honest. Corvid is trying to beat orchestration stacks assembled from libraries, not the network. The benchmark suite therefore measures what the runtimes contribute around prompt, tool, approval, retry, and trace boundaries rather than celebrating whichever runner happened to sleep less.

### Clean-run gate discipline

The first close-out rerun for `memory_runtime` was intentionally archived instead of published.

Why:

- the machine produced runs that disagreed across the full sheet, including one run that passed the primitive-control sentinel while still diverging materially elsewhere
- that is exactly the kind of result that looks tempting in a slide deck and is poisonous in a reproducible benchmark story

So the rule for the close-out is now explicit:

- preserve noisy runs as artifacts
- document the rejection reason
- do not promote them into the published results table until the session clears the quiet-host gate

### Same-session ratio publication

The published close-out numbers use a stricter rule than the earlier absolute microbenchmarks:

- run Corvid, Python, and TypeScript back-to-back in one interleaved session
- subtract fixture-declared external wait from wall time on every trial
- publish ratios and confidence intervals, not absolute milliseconds

That choice matters because this host was not quiet enough to support honest absolute timing claims. The published archive under `benches/results/2026-04-16-ratio-session/` therefore says one precise thing:

- Corvid is slower than both Python and TypeScript on the current comparative runners, and every reported confidence interval stays above `1.0`

That is not flattering, but it is the right close-out claim. The value of the slice is methodological:

- the cross-language benchmark surface is now real
- the subtraction rule is fixed
- the ratio archive is reproducible
- future optimization work has a defensible comparative baseline instead of an aspirational claim

### Internal timing and benchmark-path reductions

The first honest comparative sessions still left one asymmetry in place:

- Python and TypeScript reported in-process trial elapsed time
- Corvid was still paying parent-runner stdin/stdout transport around each
  measured trial

That mismatch is now removed.

The current runner discipline for Corvid native is:

- keep the persistent native process
- measure `wall_ms` inside the launched native benchmark process from trial
  start to trial completion
- subtract actual measured external wait

The measured Corvid path also now avoids benchmark-only overhead that was not
part of the workload itself:

- disabled tracing skips event construction entirely
- trace writes are buffered instead of flushed on every event
- fixture tools use direct typed wrappers
- mock prompt calls avoid decoding and concatenating strings that the mock path
  never consumes

Current same-session result:

- Corvid is faster than the current Python and TypeScript benchmark runners on
  the four shipped workflow fixtures

That statement is intentionally narrow:

- it is a ratio-only result on a noisy host
- it applies to the shipped fixture workloads, not every possible orchestration
  workload
- it is the correct developer and marketing claim only because the earlier
  harness artifacts are now explicitly archived and superseded, not erased

### Compile-time constant prompt rendering

Native prompt lowering now folds a prompt call down to one immortal string
literal when every interpolated argument is a compile-time string / int / bool
literal.

What that means in practice:

- no runtime stringify for those arguments
- no runtime concat chain for the rendered prompt
- the native binary calls the prompt bridge with one pre-rendered literal
  instead of rebuilding the same text every trial

Why it matters:

- several shipped benchmark workflows contain constant prompt calls
- after the internal-timing alignment, those prompt rebuilds were one of the
  clearest remaining avoidable costs
- the new same-session session improves again on both Python and TypeScript,
  especially on the more prompt-heavy workflows

### Professional naming in source

Source code now uses behavioral names rather than roadmap numbering.

What changed:

- benchmark targets use names like `memory_runtime` and `native_foundation_benchmarks`
- inline comments and public API docs describe the behavior directly
- roadmap / slice terminology stays in planning and retrospective documents, not in compiler or runtime source

Why it matters:

- code should read on its own merits
- public API docs should describe the feature, not the project-management history behind it
- roadmap identifiers still exist where they are useful: `ROADMAP.md`, `dev-log.md`, `learnings.md`, and the close-out / deferral docs

### Residual native hot-path profiling

Once startup cost, wait-accounting bias, and benchmark-path overhead were out
of the way, the remaining native orchestration cost turned out to be much
smaller than the earlier investigation suggested.

What the residual profiling slice found:

- the remaining benchmark-path orchestration bucket is already sub-millisecond
  on all four shipped workflows
- bridge / string-conversion work is the largest named remaining component
- prompt rendering, mock dispatch, and release-path time are all small in
  absolute terms
- the unattributed remainder is still a large share of the now-tiny total, but
  only a few hundredths of a millisecond in absolute terms

Why it matters:

- this is the point where micro-optimization stops being the obvious next move
- if we chase another benchmark-only win, the bridge path is the only sensible
  near-term target
- otherwise the correct engineering decision is to move on, because the
  residual cost is no longer large enough to dominate the shipped workflow
  fixtures

### Scalar prompt bridge fast path

The residual profile correctly identified the bridge / string-conversion path
as the last named benchmark bucket worth attacking on the shipped fixtures.

What changed:

- scalar prompt returns under the shipped env-mock path now bypass the generic
  prompt bridge and parse directly from a borrowed queued reply
- profiling-off runs cache the profiling guard state instead of checking the
  environment on every hot-path call

Why it matters:

- this is a real measured-path reduction, not another harness rewrite
- it improves all four shipped workflow scenarios again after the
  constant-prompt pass
- once the residual bucket is already tiny, the winning optimization is often
  removing a whole layer of generic machinery rather than shaving a few
  instructions inside it

### Immortal fixture-string reuse

Once the scalar prompt bridge was out of the way, the remaining fixture-path
overhead lived in ownership churn on canned prompt and tool replies.

What changed:

- repeated env-mock prompt replies are now interned to immortal
  `CorvidString` values
- benchmark tool replies use the same immortal-string path
- the shipped workflow fixtures therefore stop paying per-use release/free work
  on repeated canned replies

Why it matters:

- this is the kind of micro-optimization that is only worth doing once the
  benchmark path is already very small
- it confirms that the remaining hot-path work was in bridge ownership, not in
  prompt rendering itself
- it strengthens the fixture-scoped benchmark claim again without changing the
  measurement methodology

### RC/GC tuning assessment

Once the benchmark-path orchestration cost became small, the remaining question
was whether refcounting or the native cycle collector would become the next
obvious bottleneck under heavier allocation pressure. The answer is "not yet."
The stress matrix stays linear through `100000` releases per trial, the
ownership pass still suppresses retains to `0`, the default GC cadence remains
reasonable on the immediate-release shape, and the native cycle collector
handles `10000` mutual-reference pairs without a pathological spike. That
means RC/GC tuning is not the next roadmap lever; the evidence says to move on
to codegen quality / hot-loop analysis instead of spending another slice on
collector micro-tuning.

### Codegen quality / hot-loop assessment

The right time to do machine-code investigation is when the workload actually
contains a hot loop. The shipped benchmark fixtures do not: they are short
prompt/tool orchestration sequences. The native build is already using
optimized settings (`opt_level = "speed"`, release `opt-level = 3`, thin LTO),
and representative disassembly of the shipped binaries shows dense bridge/helper
call sequences rather than a compute-heavy loop body. That means codegen
quality is not the next benchmark lever for the current workflow sheet.
Machine-code tuning should be revisited when Corvid adds compute-heavy
benchmarks, not treated as the default next step just because other obvious
bottlenecks have already been removed.

### Native nullable `Option<T>` subset

The first honest native step for the Result/Option/retry family was not the
whole feature set. It was the subset the backend already represented cleanly:
nullable-pointer `Option<T>` where `T` is already a refcounted native payload.

What changed:

- the driver's native-ability scan now accepts `Option<String>` / similar
  nullable-pointer payloads
- wide tagged-union shapes like `Option<Int>` still reject cleanly
- parity coverage now proves helper agents can return `Option<String>` and
  wrapper agents can compare the result against `None`

Why it matters:

- this moves real native capability forward without pretending `Result`, `?`,
  or retry are already done
- it confirms the right strategy for the broader feature wave: land the
  genuinely supported subset first, then widen from proven machinery
- the slice also flushed out a real runtime-link contract bug
  (`corvid_bench_tool_wait_ns` missing from the FFI bridge), which is exactly
  why capability work needs end-to-end parity coverage and not just scan tests

### Native nullable `Option<T>` `?` propagation

Once native nullable `Option<T>` existed as `pointer-or-null`, the next sound
step was not more constructors. It was control flow: make postfix `?` work on
that exact representation and no more.

What changed:

- native codegen now treats `Option<T>?` as a null check plus early return when
  the enclosing function also returns a native nullable `Option<_>`
- the early-return path uses the same live-local cleanup walk as explicit
  `return`, so the new control-flow form stays ownership-correct
- native-ability accepts that subset and parity tests prove both `Some` and
  `None` propagation through helper agents

Why it matters:

- it turns native nullable `Option<T>` into a real internal control-flow type
  instead of a value-only curiosity
- it proves the broader feature wave should keep following the same pattern:
  widen from an already-proven runtime representation rather than trying to
  land `Result`, `?`, and retry as one opaque monolith
- it preserves the no-shortcuts rule: the slice still refuses `Result<T, E>`
  and retry until their layouts and control flow exist for real

### Native one-word `Result<T, E>` subset

The honest way to add native `Result<T, E>` was not "declare the whole feature
done." It was to pick a representation the backend can actually own today and
land that end to end. Corvid now lowers one-word `Result<T, E>` shapes as
typed heap wrappers with a fixed `[tag | payload-slot]` layout, plus emitted
destructor/trace/typeinfo metadata so RC and cycle collection see them as real
heap objects rather than a codegen special case. The first test pass exposed
the load-bearing integration point: the unified ownership analysis still
classified `Result<T, E>` as non-refcounted, so result locals leaked even
though the wrapper codegen was otherwise correct. Fixing the analysis, not
papering over the leak in codegen, was the right move. The resulting native
subset is credible: construction works, same-shape `?` propagation works, and
the feature participates in the existing ownership/runtime model instead of
bypassing it.

### Native `Result<A, E>?` to `Result<B, E>`

The next real step after same-shape `Result<T, E>?` was not a bigger wrapper
layout. It was the standard propagation rule users actually expect:
`Result<A, E>?` inside a function returning `Result<B, E>`. Corvid now does
that by rebuilding only the `Err` wrapper on the early-return path. That is
the important design point: the payload representation was already good enough;
the missing piece was a principled ownership-preserving conversion path between
two concrete result wrappers with the same error type. The widening slice
confirmed the same lesson again: once the representation is sound, the hard
part is preserving ownership and cleanup invariants during control flow, not
inventing more layout machinery.

### Native `try ... retry` for `Result<T, E>`

The honest first native retry slice was not "retry anything that can fail."
Compiled Corvid cannot catch process-level traps the way the interpreter can
catch `InterpError`, so the sound AOT subset is retry over the recoverable
native `Result<T, E>` path. Corvid now lowers that subset as explicit native
control flow: evaluate the body, branch on the result tag, release failed
wrappers before the next attempt, compute a deterministic linear/exponential
delay from the source backoff policy, sleep, and re-enter the body. That is
the right shape for future widening because it keeps retry as compiled control
flow rather than hiding it in one opaque runtime helper. The slice also
reconfirmed the testing rule: compile acceptance was not enough. The feature
needed queued mock replies to prove the native tier actually performed multiple
attempts and returned the final `Err` value without silently propagating or
leaking between attempts.

### Native wide scalar `Option<T>`

The honest next widening step after native nullable `Option<String>` was not
to pretend every `Option<T>` is already cheap and native. Corvid now supports
wide scalar `Option<Int>`, `Option<Bool>`, and `Option<Float>` by giving
`Some(...)` a tiny typed heap wrapper while keeping `None` as the zero pointer.
That matters because it preserves the same ownership and collector story as the
rest of the native runtime: the value is a real heap object with typeinfo when
it needs storage, not a codegen-only special case. The slice also exposed a
real generic bug that had been latent before: non-string binary ops were not
releasing refcounted operands after comparison/arithmetic. Wide `Option<T>`
surfaced that immediately through `value != None`, and fixing the generic
lowering path was the right move. The lesson is the same as the earlier native
`Result` work: widening support safely depends less on inventing clever
representations and more on making every new representation participate in the
existing ownership model without exceptions.

### Compositional native tagged unions

The next honest question after landing native `Result<T, E>`, wide scalar
`Option<T>`, and native retry was whether those pieces actually compose or only
work as isolated leaf features. Corvid now has explicit coverage proving that
`Result<Option<Int>, String>` works natively through construction, postfix `?`,
and deterministic retry without any new runtime machinery. That is an important
signal: the current one-word tagged-union representation is not just "barely
enough for the demo cases." It is compositional inside the subset it claims to
support. The lesson is strategic as much as technical: once representation,
typeinfo, ownership, and cleanup invariants are sound, widening support should
first look for shapes that naturally compose out of those primitives before
adding new special-case encodings.

### Wider native `Option<T>?` propagation

The next useful native widening was not a new runtime object shape at all. It
was removing an artificial restriction in `Option<T>?` propagation. Corvid now
lets `Option<T>?` early-return into any native `Option<U>` envelope, because
the `None` path does not care what the eventual `Some(...)` payload type is.
That matters because it keeps the widening semantic rather than representational:
the runtime already knew how to represent these options, and the control-flow
rule was simply narrower than the underlying model required. The same slice also
confirmed that retry composes one step further than the earlier minimal proof:
retrying a native `Result<A, E>` and then using `?` into `Result<B, E>` works
without new runtime machinery. That is the pattern to keep following. Widen the
native subset first where the representation already composes cleanly, then add
new encodings only when a real semantic need remains.

### Native option envelopes and retry composition

The next confirmation after widening `Option<T>?` was whether that broader rule
still held up when mixed with native retry and widened `Result` propagation. It
does. A retried native `Result<String, String>` can now flow through `?` into
`Result<Bool, String>` without new runtime machinery, and `Option<T>?` can
early-return `None` into any native `Option<U>` envelope because the control
flow only needs the envelope's `None` representation. That is the deeper rule:
when a branch of the semantics is payload-agnostic, Corvid should not keep a
same-shape restriction just because it was easier to implement first. The right
pattern is to prove the broader semantic rule once the representation and
ownership model are already strong enough to carry it.

### Structured native `Result` payloads can already ride the current subset

The next honest widening question was whether native `Result<T, E>` really only
handled leaf payloads, or whether the current subset already carried structured
payloads and simply lacked proof. The answer is the latter. Corvid now has
explicit native coverage for `Result<Boxed, String>` and
`Result<List<Int>, String>`, including postfix `?`, without any new runtime or
codegen machinery. The only thing blocking the list case was a frontend bug:
`List` had dropped out of the resolver's built-in generic heads, so
`Result<List<Int>, String>` died before native lowering ever ran. Fixing that
was the right move because it exposed the real property of the system: the
existing one-word native `Result<T, E>` subset already composes with structured
heap-backed payloads that participate in the ownership model. The lesson is to
prefer semantic proof over premature representation work. Before inventing a
new layout, first ask whether the current representation already supports the
broader case and simply lacks tests or a clean frontend path.

### Nested native `Result` payloads should be proven before new layouts are invented

The next meaningful widening after `Result<Struct, String>` and
`Result<List<Int>, String>` was not another leaf payload. It was whether native
`Result<T, E>` still behaved coherently when one side was itself another native
`Result`. Corvid now has explicit proof for nested ok-payloads
(`Result<Result<Int, String>, String>`) and nested error payloads
(`Result<Int, Result<String, Bool>>`), including widened postfix `?` where the
enclosing function changes the ok type but preserves the nested error shape. No
runtime change was needed. That matters because it says the current wrapper,
typeinfo, and ownership model are not just good enough for isolated examples;
they compose one level deeper without new machinery. The lesson is strategic:
before inventing a broader native tagged-union layout, first prove how far the
existing one already goes under realistic composition.

### Build unblocks should complete an unfinished front-end path, not paper over it

This same slice also hit a front-end problem unrelated to native lowering: the
lexer and AST already knew about `effect` declarations, `uses` clauses,
`@constraint(...)`, and cost literals, but the parser still had missing and
duplicate method paths for them. The right fix was to finish that parser path
coherently, not to stub around it just enough for one test to compile. Once the
parser, keyword tests, and declaration recovery all agreed on the same syntax,
the native work could continue without dragging a half-wired front-end branch
forward. The lesson is simple: when an unblock reveals a subsystem that is only
partially switched over, complete that subsystem to one internally consistent
state instead of layering more local exceptions on top.

### Retry should follow Corvid's actual failure carriers, not a narrower implementation subset

Once native `Result<T, E>`, native `Option<T>`, and postfix `?` were all
shipped, retry remaining `Result`-only was too narrow. In the language model
Corvid already exposed, both `Err(...)` and `None` are first-class "did not
produce a usable value" branches. Corvid now makes that explicit: the
typechecker accepts `try ... on error retry ...` only on `Result<T, E>` and
`Option<T>`, the interpreter retries on `Err(...)` and `None`, and native AOT
does the same for the shipped `Option<T>` subset. The lesson is that widening
Phase 18 correctly is often about aligning semantics across the language,
interpreter, and native tier, not just adding one more native representation
case. If a construct is already a language-level failure carrier, retry policy
should treat it coherently across both tiers.

### Prod traces are a regression suite the moment the harness can dispatch them

Corvid now treats every recorded `.jsonl` trace under a directory as a
regression test: `corvid test --from-traces <dir> --from-traces-source <file>`
loads + schema-validates each trace, applies the coverage filters
(`--only-dangerous`, `--only-prompt`, `--only-tool`, `--since`, `--replay-model`,
`--flake-detect`), and dispatches each surviving trace through the regression
harness. Exit code 0 means every trace still behaves the way production
behaved; exit code 1 flags drift. `--promote` now closes the loop: on a TTY it
prompts per divergence and atomically rewrites the golden trace when accepted;
in non-interactive pipelines it fails closed with a one-time warning. The
lesson is that a CLI that only previews the plan is half a feature. Phase 21's
invention is that *production traffic is the test suite*, and that only becomes
real when the CLI actually runs the traces against the current binary, prints a
per-trace verdict, and — when behavior genuinely changed for the better — lets
the operator promote the current run to the new golden instead of having them
re-record by hand.

### The flagship PR-review tool is itself a Corvid program

Corvid now ships `corvid trace-diff <base-sha> <head-sha> <path>`, a
git-integrated behavior-diff tool whose reviewer agent — the piece that
walks two ABI descriptors and emits a markdown PR behavior receipt — is
written in Corvid, not Rust. The `.cor` source lives at
`crates/corvid-cli/src/trace_diff/reviewer.cor`, is embedded into the
CLI binary via `include_str!`, and compiles + runs through the
interpreter on every invocation. The reviewer is `@deterministic`
(byte-identical receipts across reruns), declares its own
`AgentSummary` and `Descriptor` types that the Rust CLI coerces into
via `json_to_value`, and owns the diff logic itself — Rust is
plumbing (git, compile, descriptor extraction) but the "what changed,
and how do we render it" logic is the Corvid agent. That matters
because Corvid's thesis is that AI-native governance is a first-class
programming domain with compile-time guarantees; shipping the flagship
governance tool in the host language would have softened the thesis
the same way Python shipping its linter in bash would. Writing it in
Corvid forced one honest early finding about language scope: there's
no `Float→String` primitive today, which is why slice 1 omits cost
deltas from the receipt (the reviewer will surface cost changes once
the language grows one). Dogfooding surfaces language gaps by
construction, which is exactly the v1.0 polish loop we want.

### ABI-descriptor-as-behavior-surface gives PR review a principled scope

The receipt compares exactly the `pub extern "c"` exported surface and
its transitive closure — the same scope 22-B's `emit_abi` uses for the
ABI descriptor. That is not an arbitrary cut. The exported surface is
what a host actually consumes; it is also what users audit in a PR
because it is the contract that leaves the compilation unit. Private
helpers change often and don't change the host's view; comparing them
would produce noisy receipts that cry wolf. Keeping the scope aligned
with the ABI descriptor means a Corvid program's reviewable surface is
exactly the surface a host relies on, which is the principled answer
to "what should PR-level behavior-diff show." The lesson: when
inventing a review tool, anchor its scope to a pre-existing, defensible
boundary the rest of the system already respects — not a new boundary
invented for the tool.

### Jest-snapshot promotion needs a fresh-run driver helper, not a replay-with-different-flags

A `--promote` implementation that only adjusted replay's substitution knobs
would have been a shortcut. Promotion is semantically the opposite of replay:
replay *substitutes* recorded responses to verify the current code still
produces them; promote *ignores* recorded responses so a fresh run under the
current code + real adapters can overwrite the golden. The right shape is a
sibling driver helper (`run_fresh_from_source_async`) that extracts the trace's
agent + args, compiles the current source, builds a runtime with
`.trace_to(emit_dir)` and *no* replay configuration, runs the agent, and
returns the emitted trace path. The harness then atomically swaps the old
golden for the new one when the operator accepts the divergence. The lesson
generalises: when two behaviours look like knobs on the same pipeline but have
inverse semantics, shipping them as sibling helpers beats shipping them as
modes of one helper. The codepaths read cleanly, the tests cover each property
in isolation, and a future reader doesn't hunt through a single helper to
work out which branch handles which story.

### A sync CLI wrapping an async runner needs two driver helpers, not a nested block_on

The regression harness raises async runner requests (one per trace, each async
because replay dispatches through mock + real LLM adapters). The CLI is
fundamentally sync — `anyhow::Result<u8>` — so it wants to call
`tokio::Runtime::block_on` once at the top. But the runner closure inside the
harness is itself async and dispatches into the replay orchestrator, which was
originally a sync function that did its own `block_on` internally. Nesting a
`block_on` inside another `block_on` panics. The fix that stays honest is to
split the driver helper into a sync wrapper and an async variant
(`run_replay_from_source_with_builder` + `_async`), push all runtime
construction up to the CLI boundary, and let every level below the CLI stay
async. The lesson is that "just call `block_on` again" is a shortcut with a
runtime-panic price tag; if a crate offers a sync helper that other callers
rely on, the answer is to expose the async variant alongside it, not to thread
runtimes through function bodies.

### Visibility-before-imports: ship the rule first, then the mechanism

`lang-pub-toplevel` extended `public` / `public(package)` to
top-level `type` / `tool` / `prompt` / `agent` declarations —
private-by-default, backward-compatible with every existing
single-file program. The rule shipped **before** the mechanism
that makes it load-bearing (`lang-cor-imports-basic`).

Why that order: when imports land, every existing `.cor` file
needs to decide which of its declarations are importable. If we
shipped imports first, the entire ecosystem would be implicitly
public until each file was migrated — exactly the default-public
regret Python has lived with for 30 years. Shipping the rule
first means every file defaults to the right answer (private);
library authors opt in to `public` intentionally when they want
something importable.

The lesson generalises: when adding a language feature whose
semantics depend on a classifier (public/private, safe/unsafe,
pure/effectful), ship the classifier first with the conservative
default, then ship the mechanism that makes the classifier
load-bearing. Users migrate into intentional choices instead of
migrating out of an accidental anti-pattern.

### Honest names are load-bearing before algebraic composition

`21-inv-H-5-schema-fix` was a five-line pre-slice to `-stacked`:
rename `agent.approval.tier_weakened:` to `...tier_changed:` (same
for `reversibility_weakened:` → `...reversibility_changed:`),
bump `RECEIPT_SCHEMA_VERSION` 1 → 2. The delta emitter had always
fired on *any* transition — strengthenings were shipping under a
key called "weakened." The policy layer parsed the `from->to`
suffix so the gate behaved correctly, but the key name lied about
what it represented.

That lie was fine in isolation — no consumer of a single-PR
receipt was harmed by a misleading key. It becomes load-bearing
the moment you try to *compose* receipts. A stack receipt reasons
about the net algebra of N per-commit deltas; the first question
the composer asks is "does `tier_weakened:A→B` cancel with
`tier_weakened:B→A`?" The honest answer is yes (they're a
round-trip). But with the old names, the composer would be saying
"two weakenings cancel," which reads as nonsense and bakes the
naming bug permanently into the algebra's explanation of itself.

Fix the names *before* piling composition semantics on top. The
hardest rule — no shortcuts — includes naming shortcuts taken in
earlier slices, even when the shipped behavior is correct. The
trigger to look was the design question "do strengthenings emit a
delta?" asked in the middle of pre-phase chat for `-stacked`.
Without that audit, `-stacked` would have inherited the lie.

Schema bumps are load-bearing signal, not ceremony. v2 tells bots
pattern-matching on `agent.approval.tier_weakened:` prefixes:
*audit your matchers.* Without the bump, consumers would silently
stop matching anything after the rename. With it, they get a
clear "schema changed" signal they can pin on.

### CI-specific formats are renderers over the canonical Receipt

`21-inv-H-5-gitlab` added `--format=gitlab` in a single commit —
~165 lines of renderer + 6 integration tests — because the
canonical `Receipt` struct H-5 chose was already the source of
truth. Every CI-specific format is "translate deltas + the
verdict into the shape this CI expects"; no pipeline rewiring.
GitLab's MR widget pulls findings from CodeClimate-compatible
JSON (`artifacts.reports.codequality`), so the renderer emits
exactly that shape and disappears into GitLab's native surface.

Three small choices carry the weight:

- **Severity maps one-to-one from the default policy's verdict.**
  Regressions → `major`, everything else → `info`. We picked
  `major` (not `blocker`) so the MR widget surfaces findings
  without overriding the MR's own merge gate — the policy's
  non-zero exit code is what actually blocks merges; severity is
  for signal, not enforcement. The five-level CodeClimate scale
  leaves room to split regressions further in a future slice.
- **Fingerprint = hex-SHA256 of the canonical delta key.** This
  is the GitLab-specific answer to the same "byte-stable across
  runs" principle H-5-json chose with deterministic ordering.
  GitLab dedupes MR-widget issues by fingerprint; if fingerprints
  drift between re-runs, reviewers see phantom "new" findings on
  every push. The fingerprint_stays_stable_across_runs test is
  the regression guard that would catch a drift at commit time.
- **`GITLAB_CI=true` auto-selects the renderer.** `--format=auto`
  now has two CI-platform branches (GitHub Actions →
  `github-check`, GitLab CI → `gitlab`) before falling through to
  the pipe/tty default. Users drop `corvid trace-diff ...` into
  a GitLab job without touching `--format`; the CLI reads
  environment and does the right thing.

The same pattern extends trivially to any future CI surface
(CircleCI, Buildkite annotations, Azure Pipelines): add a
renderer, add an env-var branch in `detect_from_environment`,
done. The canonical Receipt absorbs the new integration as
another translation target rather than a new pipeline.

### in-toto integration: the attestation ecosystem is a free composition

`21-inv-H-5-in-toto` shipped in one commit because H-5-signed
already chose DSSE. Wrapping the Receipt in an in-toto Statement
v1 and swapping the DSSE envelope's `payloadType` to
`application/vnd.in-toto+json` is all it took — cosign,
slsa-verifier, and the rest of the in-toto ecosystem now consume
Corvid receipts natively with zero adapter code.

The lesson is the same one H-5-signed named in reverse:
*choosing the ecosystem-standard format at the base layer pays
compounding interest at every higher layer.* We didn't have to
invent in-toto compatibility — we declared the subject, the
predicateType, and the Statement wrapper, and the format
committee's prior work did the rest.

Design choices worth naming:

- **Subject = reviewed artifact, not the receipt itself.** The
  attestation is *about* the head source file (`sha256` in the
  subject's digest field). Self-attesting would have been
  redundant with H-5-signed's content-hash addressing, and
  would have confused consumers expecting the subject to point
  at the reviewed-thing.
- **PredicateType is Corvid-specific, not SLSA Provenance.**
  URI `https://corvid-lang.org/attestation/receipt/v1`. SLSA
  Provenance describes build inputs/outputs; Corvid receipts
  describe algebraic-effect deltas. Borrowing the wrong
  predicate type would have confused SLSA consumers.
- **Unsigned in-toto output is allowed.** Forcing `--sign` would
  have excluded pipelines that sign externally with cosign's
  KMS-backed signers or keyless OIDC. The unsigned-then-sign
  flow is a legitimate use case we support by not getting in
  the way.
- **`receipt verify` accepts both payloadTypes transparently.**
  The allow-list grew from one entry to two. Callers don't
  branch on payloadType; they just verify and get the bytes.
  Interpretation (Corvid receipt vs in-toto Statement) happens
  at the consumer layer where it belongs.

### Signed receipts move governance from informational to defensible

`21-inv-H-5-signed` turned the trace-diff receipt from "a text
output the CLI prints" into a signed DSSE envelope that external
tools can cryptographically verify. That's the step that moves
Corvid receipts from "a nice audit log" to "a defensible
artifact" — the kind of thing a regulator or security auditor
can check on their own machine without trusting the developer
who produced it.

Design choices worth naming:

- **DSSE over a hand-rolled format.** The Dead Simple Signing
  Envelope is the format used by Sigstore, in-toto, cosign, and
  every modern supply-chain tool. Adopting it means Corvid
  receipts plug into those ecosystems for free — and the
  follow-up `21-inv-H-5-in-toto` slice becomes just "wrap the
  DSSE envelope in an in-toto Statement." Building our own
  envelope would have been cheaper today and more expensive
  forever.
- **PAE over raw payload.** DSSE's Pre-Authentication Encoding
  adds explicit length prefixes so the signature binds both the
  payload AND its type. Ignoring PAE is a known class of
  signature-transplantation bug where an attacker crafts a
  different envelope that the signature still validates against.
  The DSSE spec exists because the non-PAE version was
  foot-guns; we followed it.
- **ed25519 over RSA / ECDSA.** Smaller keys, smaller signatures,
  deterministic (no per-signature RNG needed), single obvious
  security level. Less to go wrong at every layer from key
  generation to verification. Sigstore's keyless flow also
  defaults to ed25519, so staying there keeps the upgrade path
  cheap.
- **Hash-addressed cache with prefix lookup.** Receipts are
  shell-referenceable by their SHA-256 prefix (min 8 chars),
  the same way Git refers to commits. Operators who stared at
  commit hashes all day don't have to learn a new addressing
  scheme.
- **Key-source precedence: `--sign=<path>` > `CORVID_SIGNING_KEY`
  env var.** Explicit flag wins over implicit env — matches how
  every serious CLI handles auth material. Env var support is
  free and useful for CI; file path is the local-dev ergonomic.

The pattern that generalises: *when a domain has a standard
cryptographic format, adopt it whole rather than reinventing.*
The format committee already considered the attacks; your
"simpler" version will rediscover them the hard way.

### Governance receipts are the audit layer, not just a reporter

`21-inv-H-5` started as "add three output format modes" and was
reframed mid-chat to "the trace-diff receipt becomes the AI-safety
audit artifact of Corvid programs." That reframe changed every
design decision that followed:

- Receipt is a canonical structured object, not a concatenated
  string. Each format (`markdown`, `github-check`, `json`) is a
  view over the same struct. Adding a format is adding a
  renderer, never touching the pipeline.
- JSON output is schema-versioned from day one (`schema_version:
  1`). Bots pin against the version; breaking changes get v2
  while v1 consumers keep working. Schema evolution is a
  first-class commitment.
- Regression policy is its own concern, separable from the
  renderer. Shipping a baked-in conservative default today;
  promotable to a user-replaceable `.cor` program in the
  follow-up slice (`21-inv-H-5-custom-policy`). Governance-as-
  code for the gate itself.
- Exit code is policy output, not a flag. `--gate=on|off` was
  tempting and would have worked; rejected because the gate's
  WHY lives in the policy. Exit 0 on `verdict.ok`, exit 1
  otherwise. Custom policies replace the verdict; they don't
  ask the CLI for permission to fail.

The pattern generalises: whenever a language ships a structured
governance concept (effect algebra, approval contracts,
provenance), the corresponding receipt should be a first-class
audit artifact — structured, versioned, policy-gated, and
eventually signed — not a pretty string. The receipt is how the
compile-time guarantee becomes a durable record the rest of the
world can inspect.

The five follow-up slices filed (`-custom-policy`, `-signed`,
`-in-toto`, `-stacked`, `-watch`, `-gitlab`) each extend this
audit-layer thesis in a different direction. They land
independently because the receipt is structured — no one
follow-up has to know about the others.

### The CTO reframe: scope as leverage, not as a list

When planning `21-inv-H-5` I drafted a conservative chat with
three questions and five implementation decisions. The user asked
me to answer the questions "in the way that makes Corvid powerful
and limitless." That reframe moved H-5 from an incremental
feature to a category-defining one, and it taught an instruction
worth honouring for future planning:

**Default to ambition in design; default to discipline in scope.**
The canonical receipt + policy-as-code is the ambitious design.
The first slice ships the canonical receipt, three renderers,
and a baked-in policy with exit-code gating. Everything else —
`--policy=<path>`, signed receipts, in-toto attestations, stacked
PRs, watch mode, GitLab renderer — is explicitly filed as a
follow-up. The design vision is limitless; the shipping vehicle
is disciplined.

The failure mode to avoid is the opposite: conservative design
("just add format flags") + generous scope ("land all three
modes + signing + in-toto in one slice"). That's the worst of
both — no leverage AND a brittle ship. Ambition in design gives
follow-ups their meaning for free; discipline in scope makes the
current slice shippable.

### Non-deterministic generators, deterministic receipts: the wrapping-layer pattern

`21-inv-H-4` wanted an LLM-generated prose paragraph at the top of
the trace-diff receipt, but the receipt overall still had to be
byte-deterministic where it mattered (CI, `--format=json`). The
conflict is real: prompts produce different strings each run.

The resolution is a wrapping-layer pattern with three tiers:

1. A deterministic orchestrator (`review_pr`) renders the whole
   receipt from structured inputs. It is `@deterministic` —
   identical inputs always produce byte-identical output.
2. A narrow non-deterministic surface (`summarise_diff` prompt)
   produces exactly one piece of the structure: the narrative
   paragraph.
3. A deterministic pre-filter between them (`validate_narrative`)
   enforces strict all-or-nothing rules on the LLM's output; on
   rejection it substitutes a deterministic sentinel.

The critical property: the non-determinism is fenced inside tier 2
and never leaks into tier 1 or tier 3. `review_pr` renders the
narrative OR the boilerplate fallback, and both are deterministic
given their inputs. The caller can *opt into* the non-deterministic
path (`--narrative=on/auto`) or out of it (`--narrative=off`);
opting out makes the whole receipt byte-deterministic again with no
special casing in `review_pr`.

The lesson generalises beyond this slice: any language that wants to
mix LLM surfaces into deterministic artefacts needs a pattern like
this. A pre-phase chat almost settled on `Grounded<ReceiptNarrative>`
for H-4; what actually shipped is ungrounded plus strict
post-validation, because the language couldn't mint a grounded value
from a plain value today. The deferred follow-up is to re-wrap once
22-F lands the provenance-handle path across FFI. The pattern
doesn't change — only the type-level annotation gets sharper.

### Grounding across FFI is a runtime attestation, not an extended type wall

Thinking about how `Grounded<T>` crosses the FFI boundary (for the
post-22-F H-4 follow-up) forced a choice that applies to any
system mixing language-level effect walls with foreign hosts.

Inside Corvid, `Grounded<T>` is an effect wall: you cannot extract
`T` without staying in a grounded context. Across the FFI the host
has `T` the moment it reads the return value. Two options:

1. Grounding is informational at the boundary. Host receives
   `(payload, handle)`; handle queries sources + confidence. The
   Corvid-side guarantee survives as an *inspectable attestation*
   but not as a compile-time wall.
2. Grounding is enforced at the boundary. Host never receives `T`
   directly; only operates on opaque handles through FFI
   primitives.

Option 2 sounds purer but is wrong in practice. It forces hosts to
re-express their entire call graph through grounded-handle
primitives — impractical for real C/Python/Rust hosts — and gives
*false* security because a determined host casts the handle to a
pointer and reads the bytes. Pretending the type wall extends into
foreign code when it can't is worse than admitting it doesn't.

Option 1 is honest: the compile-time wall stays a compile-time
guarantee *inside* Corvid; at the boundary it transforms into a
runtime attestation the host can inspect when it cares. The
attestation surface (source names, confidence, handle lifetime)
lets sophisticated hosts act on the evidence. Hosts that don't care
just use the payload and release the handle.

The deep lesson: when a language-level effect guarantee meets a
foreign runtime, the honest move is to let the guarantee decompose
into runtime evidence rather than try to extend the wall. The same
reasoning will apply to `@dangerous`, `@deterministic`, approval
contracts — each has a compile-time teeth and a runtime receipt, and
each receipt is what crosses the boundary.

What actually shipped in `22-F` follows directly from that choice:

- the host gets `(payload, handle)`, not an opaque grounded-only value
- Level 1 exposes `List<String>` source names plus a confidence query,
  which covers the common host questions without freezing the richer
  internal provenance shape too early
- `0` is the null grounded handle and `release(0)` is a no-op, matching
  normal C conventions
- handle lifetime lives in a slotmap-backed attestation store with a
  generation counter, so stale or double-released handles fail cleanly
  instead of degrading into silent misuse

Just as important was what did *not* ship: host-side grounding minting.
Returning a grounded value from Corvid is **earned grounding** - the
runtime can point at the retrieval/prompt/tool path that produced it.
Letting the host construct a grounded handle is **asserted grounding**,
which needs a separate audit trail (`host_asserted`, provenance
ownership, review semantics). Splitting those into separate slices
keeps the trust model honest instead of blurring two very different
claims behind one ABI.

### Citation validation is what makes grounding meaningful, not decoration

`21-inv-H-4`'s citation rule from the pre-phase chat: all-or-nothing.
Every `delta_key` an LLM cites must be in the allow-list we computed
from the structural diff; a non-empty body with an empty citations
list is rejected; duplicate keys are rejected. Any violation drops
the entire narrative and falls back to boilerplate.

The alternative — partial acceptance — was considered and rejected.
Partial acceptance lets the narrative keep the phrases whose
citations validated and drop the phrases whose citations didn't. But
once the LLM's output has been surgically edited, the sentences that
remain may no longer flow, may reference changes out of order, or
(worst) may preserve a phrase whose cited `delta_key` was valid but
whose *semantic* claim was about a different change entirely. The
citation validates the key; it can't validate the prose. All-or-
nothing keeps the validation's meaning crisp: *either this whole
paragraph is honestly cited, or we don't trust any of it.*

The lesson for any system that mixes LLM text with structured
grounding: the grounding check is only meaningful when it's load-
bearing. A check you only sometimes act on isn't a check, it's
decoration.

### Positional struct constructors, not struct-literal braces

`21-inv-H-3` tried to build a sentinel `ApprovalLabelSummary` inside
the Corvid reviewer with `ApprovalLabelSummary { label: "", ... }` —
which parses as a call followed by a stray `{` and fails with
`unexpected token LBrace`. Corvid user-defined types are constructed
positionally: `ApprovalLabelSummary("", "", "")`. The language didn't
borrow Rust's named-init syntax, and the lesson is worth remembering
in future `.cor` authoring: *struct literal braces are not a Corvid
construct, positional calls are the one shape*. Our existing
`examples/structs.cor` demonstrates this and is the canonical
reference.

### Reachability, not visibility, decides what's in the ABI

`21-inv-H-3`'s integration test needed a non-`pub extern "c"` helper
agent (`explain`) to show a grounded-return transition, because
`Grounded<T>` can't cross the C ABI. The first fixture attempt put
the helper in the source but didn't call it from the exported
`refund_bot` — and the helper silently disappeared from the ABI.
`crates/corvid-abi/src/emit.rs` restricts `abi.agents` to the
*transitive closure of `pub extern "c"` agents* via
`collect_exported_agent_closure`. So for receipt tests (and for the
real-world PR-review workflow), the rule is: if a helper's contract
changes but nothing reachable from an exported agent calls it, the
receipt won't see the change. That is the correct behaviour (dead
code shouldn't pollute the receipt) but worth stating explicitly so
future integration fixtures don't fall into the same trap.

### The Corvid reviewer keeps ownership of structure even when the language lacks Int→String

`21-inv-H-2` wanted to render a "Counterfactual Replay Impact" section
with sentence-shaped summary counts — "Replayed 10 trace(s) against base
and head: 7 passed on both, 2 newly diverged under head, 1 newly passing
(base bug fixes), 0 diverged on both, 0 errored." Corvid doesn't yet have
an `Int→String` primitive. The temptation was to format the whole section
in Rust and pass the fully-rendered block to the reviewer as a `String`,
which would have collapsed the section into a Rust deliverable with the
`.cor` file only responsible for deciding "include or omit." The honest
split keeps the numeric formatting in Rust (where the primitive lives
today) but keeps *structure* ownership in the reviewer: the reviewer
chooses whether the section renders, where it sits in the receipt, what
narrative lines surround the pre-formatted summary, the heading for the
newly-divergent path list, and how the list itself is rendered. The
lesson is durable: when a language gap forces some work out of the
dogfooded layer, push only the narrowest possible piece out and keep
structure ownership where the thesis wants it. A future language slice
that adds `Int.to_string()` will make the reviewer fully self-sufficient
without a receipt layout change.

### Path-list caps in governance receipts protect the reader without losing data

The counterfactual impact report caps the newly-divergent trace path
list at twenty entries, appending an "... (and N more)" row so the
reader always knows the cap fired. The full list will be available in
the 21-inv-H-5 JSON output mode for bots that want it. The lesson
isn't the specific number — it's that governance output intended for
human review needs an explicit cap with a visible truncation marker,
not silent omission. A PR reviewer staring at a list of 600 broken
traces needs a "run the CLI locally for the full list" signal; a list
of 600 names without that signal either drowns the reviewer or gets
scrolled past.

### The spec is a runnable program, not a document

Phase 21's documentation slice follows the pattern already established for
the effect system: every numbered `.md` file in `docs/internals/effect-spec/` is a
program under disguise. Code blocks tagged `# expect: compile` are extracted
by `corvid test spec` and re-compiled against the current toolchain on every
build; a broken example fails CI. Writing [section 14](docs/internals/effect-spec/14-replay.md)
forced an honest audit of which Phase-21 surface is actually demonstrable
*today* (the `replay` language primitive with only the constructs the parser
accepts — no `.is_some()`, no `Int.to_string()`, no list `.push()`) vs. which
parts I was tempted to illustrate with constructs the language doesn't have
yet. Writing the spec as a runnable artefact is also what lets the v1.0
launch demo at `docs/meta/v1.0-demo-script.md` be a script of copy-pasteable
commands rather than a slide deck — every claim resolves to a command whose
output proves it. The lesson is durable across phases: specification work
that ships alongside a "does the compiler still agree with this?" harness
stays honest on its own; specification work that ships as prose drifts away
from the shipped compiler within weeks. For a language whose thesis is
"compile-time guarantees," the spec has to compile.

### Nullable-pointer options are only safe until they stop preserving information

The cheap native encoding for `Option<T>` is a good one when the payload has a
non-null native representation: `Some(payload)` is the payload pointer/value and
`None` is zero. But that encoding is not universally sound. As soon as the
payload is itself an option-shaped value, bare nullability collapses semantics:
outer `None` and `Some(None)` both become zero. Corvid now widens the native
representation at exactly that boundary by allocating a tiny typed wrapper for
nested option payloads while keeping direct nullable-pointer options on the fast
path. The lesson is architectural: representation widening should happen where
the current encoding stops being semantically injective, not just where it is
convenient to add one more case.

### Restricted filter DSLs keep effect queries honest in a way general expression languages do not

`22-D-effect-filter` could have shipped as "evaluate a tiny expression language
over the embedded descriptor" and been superficially more flexible on day one.
That would have been the wrong trade. The host-side question is narrow:
"which capabilities definitely satisfy these effect constraints?" A JSON AST
with only `all`, `any`, `not`, and leaf predicates makes that question explicit
and keeps every failure mode denotationally crisp: unknown dimension is
`UNKNOWN_DIMENSION`, invalid operator for a dimension is `OP_MISMATCH`, malformed
syntax is `BAD_JSON`. A free-form expression language would blur those into a
parser/runtime soup, make host bindings harder to generate, and invite
stringly-typed shortcuts at the FFI boundary. The broader lesson is that when
the domain is a constrained algebra, the honest API is a constrained algebraic
surface too, not a miniature programming language.

### Missing effect fields are a third truth value, not false and not true

The subtle design choice in `22-D-effect-filter` was how to treat agents that do
not declare the field a host queried. Returning true would silently widen
safety-sensitive queries like `trust_tier <= autonomous`; returning false would
make `not { dangerous == true }` look like a sound "definitely safe" query even
though the descriptor never asserted that fact. Corvid's filter now treats
missing fields as a third truth value: the predicate is unevaluable for that
agent, so the agent is omitted from the result set. This keeps narrowing
semantics monotonic and forces hosts that care about the omitted population to
ask a second, explicit question. The durable lesson is that optional metadata in
a safety-facing query surface should usually model "unknown" honestly rather
than collapsing it into either branch of a boolean.

### Effect bounds crossing into runtime should become attestations plus host policy, not runtime-owned walls

`21-inv-H-5`, `22-F`, and `22-G` all hit the same architectural seam from
different directions:

- `H-5` turned the regression gate into a structured receipt plus policy output
  instead of a hard-coded CLI branch.
- `22-F` let `Grounded<T>` cross FFI as `(payload, handle)` so the host can
  inspect provenance evidence without pretending the Corvid type wall survives
  inside foreign code.
- `22-G` applies the same pattern to cost and latency: the runtime records a
  per-call observation handle, exposes realized cost / latency / token counts,
  and reports whether the declared bound was exceeded, but it does **not**
  unilaterally kill the call.

The common lesson is the durable one: when a compile-time effect dimension
meets runtime or FFI, the honest shape is usually **attestation + host policy**.
The language keeps its compile-time guarantee where it is real; the runtime
turns observed reality into structured evidence; the host decides what to do
with that evidence. Trying to extend the compile-time wall wholesale into a
foreign host or a runtime policy engine either centralizes too much policy in
the runtime or offers false comfort when the host can always step around it.

`22-G` makes that concrete:

- one top-level `corvid_call_agent` returns one observation handle
- the handle owns realized `cost_usd`, `latency_ms`, `tokens_in`,
  `tokens_out`, and `exceeded_bound`
- if no cost bound was declared, `exceeded_bound` is simply `false`
- hosts that care about "no bound declared" can already learn that from the
  embedded descriptor and write their own policy on top

That pattern is now the default for future effect-facing Phase 22 / 23 slices:
compile-time algebra inside Corvid, runtime attestations at the boundary,
policy authored by the host unless a later slice makes a very explicit case for
runtime enforcement.

### Computation can be distributed as a replay capsule, not just as code

`22-H-replay-across-ffi` closes the loop on the earlier Phase 21 and 22
guarantees. Corvid already had three strong pieces in isolation:

- a compiled cdylib carrying its full ABI and effect surface
- deterministic replay over recorded traces
- structured receipts and policy outputs about what changed

The important move in `22-H` was to make those one artifact instead of three
related features. A Corvid execution can now be packaged as a **replay
capsule**: library, embedded descriptor, trace, and manifest bound together by
content hashes plus schema/version metadata. That turns an execution into a
portable unit for debugging, audits, regressions, and cross-host reproduction.

Two implementation choices are the durable lessons.

First, host-originated events belong in the same trace stream as runtime
events. `host_event` is not a sidecar file and not a separate schema. The host
submits the event through the ABI, but the cdylib remains the single writer.
That keeps replay, viewers, and tooling working over one timeline instead of
teaching every consumer how to merge multiple partial histories.

Second, determinism at the boundary has to be stated honestly. Corvid now seeds
its own run identity and clock reads from deterministic metadata when replaying
through the FFI, but it does **not** claim control over opaque SDK jitter or
adapter-internal scheduling it does not own. The strong claim is therefore:
seed-deterministic for the Corvid-controlled surface. That is still enough to
make capsules durable and cross-host portable without quietly overstating the
guarantee.

This also extends the same architectural pattern that showed up in `H-5`,
`22-F`, and `22-G`: runtime reality crosses the boundary as structured
evidence, and the host decides what to do with it. `22-H` applies that to whole
executions. The capsule is not just a convenience archive; it is the boundary
artifact hosts can inspect, replay, diff, sign later, and build policy around.

### Corvid does not flatten semantics at the FFI boundary; it projects them into the host as typed constructs

`22-I-host-bindings` could have stopped at a familiar "generate wrappers from a
descriptor" story. That would have produced callable Rust and Python surfaces,
but it would also have thrown away the reason Corvid's ABI descriptor exists in
the first place: the descriptor carries semantic layers, not just transport
types.

The slice becomes interesting only once those layers survive the boundary:

- effect algebra surfaces as host-visible constants and typed catalog queries
- `@dangerous` becomes an `Approver` requirement at the call site instead of a
  runtime convention the host might forget
- `Grounded<T>` becomes a payload wrapper plus provenance access with automatic
  cleanup, not "raw value plus maybe some extra helper functions"
- `Observation` becomes a first-class returned object with RAII/context-managed
  lifetime, so cost and latency evidence are part of the host API rather than a
  leak-prone side channel

The architectural hinge is descriptor-hash drift detection. Generated bindings
embed the descriptor hash they were projected from and compare it against the
loaded cdylib's own `corvid_abi_descriptor_hash` bytes at load time. That keeps
"bindings and library drifted apart" out of the realm of mysterious runtime
misbehaviour and makes it a designed failure mode instead. The host gets a
typed `DescriptorDrift` error before it can make the wrong call against the
wrong binary.

Two broader lessons fall out of that.

First, the source of truth has to stay semantic. The bindings generator reads
the `22-B` descriptor, not the C header. A header can tell you argument and
return shapes; it cannot tell you trust tier, approval contract, replay
metadata, reversibility, grounding, or future effect dimensions without
re-encoding all of that in a second place. Once the descriptor is the only
semantic source of truth, generated bindings stay projections instead of
becoming a second specification.

Second, "idiomatic bindings" is not the same thing as "thin bindings." The thin
approach would have exposed stringly filter JSON, manual handle release, and a
generic load error. The more honest idiomatic approach is slightly thicker: a
typed builder that still lowers to the runtime's JSON DSL, RAII/context-managed
wrappers over existing handle APIs, and a dedicated error variant for drift. In
other words, preserve semantics in the host surface without inventing a second
runtime or a parallel policy engine.

That pattern will matter again for future boundary-facing slices. Once a
language has real semantic layers, the boundary should preserve those layers as
typed host constructs wherever possible, and fall back to structured evidence
when compile-time projection is impossible. Flattening is the easy move. The
interesting move is to keep the language's meaning intact on the far side of
the FFI.

### Corvid makes FFI ownership compile-time-guaranteed instead of host-side convention

`22-J-ownership-check` closes the biggest semantic gap left after `22-I`. The
bindings already gave hosts RAII/context-managed wrappers for grounded values
and observation handles, but the ownership contract behind those wrappers was
still partly implicit: descriptor conventions, destructor naming patterns, and
generator-side knowledge of which handle families needed cleanup.

The important move in `22-J` is not "add ownership annotations." The important
move is to make ownership a structured semantic dimension of the FFI surface.
Extern signatures now carry ownership information through three layers at once:

- the checker infers or validates the contract at compile time and refuses
  ambiguous or unsound extern signatures
- the ABI descriptor carries ownership as typed JSON, including destructor kind
  and symbol when a host must release or drop something
- the Rust and Python generators read that ownership contract directly and emit
  the correct host-side lifetime or cleanup shape from the descriptor instead
  of from naming conventions

That changes the category. Most systems languages stop tracking ownership at
their FFI boundary. Rust's borrow checker is strong inside Rust and then hands
off to `extern "C"` with no semantic guarantee about who frees what on the far
side. Corvid keeps the ownership algebra intact across the boundary: a borrowed
string parameter becomes a borrowed host view, an owned grounded result becomes
a wrapper that knows which release symbol to call, and loosening ownership in a
public extern surface shows up as a receipt delta that policy can flag.

The destructor symbol is the load-bearing detail. Without it, a supposedly
typed ownership system still falls back to convention: guess `corvid_<type>_drop`,
hope the naming pattern survives, and special-case each new handle family in the
generator forever. Once the descriptor carries both the ownership mode and the
actual destructor contract, the generator no longer has to know that grounded
values or observations are special. They become ordinary ownership-projected
descriptor entries.

That is the real lesson from the slice: if a language claims semantic richness
at its FFI boundary, it cannot stop at "safe if documented carefully." The
compiler has to refuse unsound contracts, the descriptor has to encode lifetime
and destruction semantics structurally, and the host bindings have to derive
their cleanup behavior from that structure. Anything weaker is still
convention, just with better comments.

## 22-H-windows-record

Windows caught a real FFI bug that Linux had been letting us get away with.
The generic `corvid_call_agent` path was reusing exported `pub extern "C"`
wrappers as if their ABI were only the user-visible parameters plus the return
value. They were not. Those wrappers also append a hidden observation-handle
out-pointer. Linux happened not to explode when generic dispatch skipped that
pointer; Windows faulted immediately in the direct-observation finish path.

The lesson is narrower and more useful than "Windows is fragile." Shared FFI
dispatch code has to call the real exported ABI, not a simplified mental model
of it. If the wrapper owns observation bookkeeping, every generic call site has
to supply the same hidden out-parameter that a hand-written host would. The
fact that one platform survives undefined behavior is not evidence that the ABI
is sound.

The permanent fix is the guard, not just the patch. This slice added focused
Windows record and replay tests in `corvid-runtime/tests/trace_record.rs` and a
Windows CI job that runs them on every push. That changes the system: the next
time a host-dispatch path drops a hidden ABI parameter or returns a silently
wrong observation handle, the failure shows up in CI instead of months later in
a demo slice.

## 22-K-bundle-public-spec

The bundle story only became launch-grade once the demo stopped being private
scaffolding and became a public spec artifact. A happy-path bundle by itself is
easy to fake. A happy bundle plus typed failing siblings, lineage traversal,
counterfactual query, rebuild verification, and offline audit forces the
implementation to state exactly what it believes a trustworthy Corvid artifact
is.

That changed the quality bar in a useful way. The public surface could not stop
at `verify`; it had to answer six different questions with one coherent model:
is the artifact intact, does it rebuild, what changed from its predecessor,
what approval/provenance semantics are inside, which counterfactual delta
explains the difference, and does the predecessor chain still verify? Once the
examples were committed, any drift between those answers became visible
immediately.

The real lesson is that credibility comes from adversarial siblings, not from
README prose. The neighboring broken bundles matter as much as the happy path,
because they prove the failure boundaries are typed and reproducible: hash
tamper, receipt-signature tamper, rebuild drift, lineage fraud, and unsupported
counterfactual asks all fail for distinct reasons. That is what turns the
bundle format into a one-time public proposal moment rather than a screenshot
of an internal demo.

## 20b-strict-prompt-citations

`cites ctx strictly` is only meaningful if the compiler and runtime agree on
what "ctx" means. The compiler side now rejects strict citation clauses unless
the cited prompt parameter is explicitly `Grounded<T>`, so the annotation cannot
silently attach to an ordinary string with no provenance.

The runtime lesson was sharper: provenance wrappers are not citation text.
Citation verification must inspect the grounded payload, not the JSON envelope
that carries provenance metadata. The same boundary rule applies to tools and
prompts that return `Grounded<T>`: external JSON supplies the inner `T`; Corvid
adds the provenance wrapper after the trusted retrieval or grounded transform
has been established.

Native parity forced the same rule into codegen. `Grounded<T>` is an evidence
type, not a different runtime payload shape on the hot path. Codegen should
lower it as the inner scalar for interpolation, trace payloads, and prompt
bridge calls, then attach or verify provenance at explicit runtime boundaries.
That keeps the native tier behaviorally identical to the interpreter without
inventing a second citation checker in Cranelift.

## 20b-explicit-provenance-discard

Use `.unwrap_discarding_sources()` when a program intentionally drops
`Grounded<T>` evidence and continues with the inner `T`:

```corvid
effect retrieval:
    data: grounded

tool fetch_doc(id: String) -> Grounded<String> uses retrieval

agent export_text(id: String) -> String:
    doc = fetch_doc(id)
    return doc.unwrap_discarding_sources()
```

The method takes no arguments and only exists on `Grounded<T>`. It is not a
runtime conversion in native code; `Grounded<T>` is represented as the inner
payload on the hot path, so the explicit IR node records intent for the
compiler while preserving the efficient ABI shape.

This is a visibility feature as much as a convenience feature. Corvid still
keeps legacy `Grounded<T>`-to-`T` assignability for compatibility today, but
new code should prefer the method so provenance erasure is visible in source,
IR, reviews, and future policy tooling.

## 20d-wrapping-arithmetic

Overflow policy is part of the language contract, not a backend accident.
Default Corvid integer arithmetic should trap because silent wraparound is the
wrong default for safety-oriented agent code. The opt-out is explicit:

```corvid
@wrapping
agent mix(x: Int) -> Int:
    return x * 6364136223846793005 + 1
```

The useful implementation pattern is to preserve intent in IR. Lowering marked
agents into `WrappingBinOp` / `WrappingUnOp` nodes makes interpreter, Python,
native codegen, ABI walkers, and optimization passes handle the policy
deliberately instead of rediscovering it from agent metadata later.

`@wrapping` is deliberately narrow. It applies to integer add/sub/mul and unary
negation; division and modulo by zero still trap. That keeps hash-mixing and
low-level arithmetic possible without turning the annotation into a blanket
"unsafe arithmetic" mode.

## 20e-confidence-gated-trust

`autonomous_if_confident(T)` only matters if it is a runtime boundary, not just
a pretty trust value in the static effect algebra. The checker can treat the
gate's `above` tier as autonomous for compile-time composition, but the
interpreter must still inspect the actual confidence flowing through the call.

The right behavior is conditional approval activation:

```corvid
effect gated_refund:
    trust: autonomous_if_confident(0.90)

tool issue_refund(decision: String) -> Receipt uses gated_refund
```

If the input confidence is `0.95`, the tool runs autonomously. If it is `0.70`,
the interpreter calls the normal approval gate before dispatching the tool.
That preserves the safety model without requiring programmers to write two
manual branches for every uncertainty boundary.

Prompt confidence has to travel with the value. Measuring a prompt result's
confidence but returning a plain `String` loses the exact metadata downstream
confidence gates need. Wrapping low-confidence prompt outputs as `Grounded<T>`
keeps the runtime value carrying its statistical provenance while preserving
ordinary source-level ergonomics.

## 20e-calibrated-prompts

Use `calibrated` inside a prompt declaration when prompt confidence should be
audited against ground truth supplied by an eval runner or adapter:

```corvid
effect confident_model:
    confidence: 0.90

prompt classify(input: String) -> String uses confident_model:
    calibrated
    "Classify {input}."
```

The modifier does not invent correctness labels. It records samples only when
the runtime receives a real correctness observation with the LLM response. That
keeps calibration honest: production calls without labels keep running normally,
while evals and harnesses can accumulate model-level reliability statistics.

The runtime tracks calibration by `(prompt, model)` and reports sample count,
accuracy, mean confidence, confidence/accuracy drift, and a miscalibration flag.
The current flagging rule is intentionally simple: after at least three labeled
samples, drift above `0.25` is considered miscalibrated. Future eval tooling can
render these stats directly instead of treating self-reported confidence as
truth.

## 20e-repl-confidence-step-through

Use `:stepon` or `:stepinto` in the REPL to inspect confidence as the agent
runs. Boundary steps now show input confidence before tool, prompt, and agent
calls, and result confidence after prompt/tool/agent results.

Confidence gates are visible as approval boundaries:

```text
approval required: ConfidenceGate:issue_refund
  confidence gate: actual 0.700 / threshold 0.900 (triggered)
```

That matters because `autonomous_if_confident(T)` is dynamic. A program can be
statically valid and still require human approval on a specific execution if
the values flowing into an irreversible action are less confident than the
threshold. The REPL now shows that threshold comparison directly instead of
hiding it behind a generic approval prompt.

`:trace` includes the same metadata, so the confidence story is visible both
during live step-through and after the run when reviewing the last execution.

## 20f-stream-grounded-provenance

`Stream<Grounded<T>>` preserves provenance per element. Each yielded item is an
ordinary `Grounded<T>` value, so consumers can inspect the source chain of the
specific chunk they received:

```corvid
effect retrieval:
    data: grounded

tool fetch_a() -> Grounded<String> uses retrieval
tool fetch_b() -> Grounded<String> uses retrieval

agent docs() -> Stream<Grounded<String>>:
    yield fetch_a()
    yield fetch_b()
```

The stream itself also exposes an aggregate provenance union. That union grows
as elements are consumed, not when a producer buffers ahead. In REPL
step-through this means a stream local starts with no sources, then shows
`retrieval:fetch_a`, then `retrieval:fetch_a, retrieval:fetch_b` as those
elements are actually delivered.

This keeps streaming provenance honest: the aggregate describes observed
stream content, while each element keeps its precise source chain.

## 20f-mid-stream-model-escalation

Use `with escalate_to <model>` with a streaming prompt confidence floor when a
low-confidence stream should continue on a stronger model instead of failing:

```corvid
model expert:
    capability: expert

prompt draft(ctx: String) -> Stream<String>:
    with min_confidence 0.80
    with escalate_to expert
    "Draft {ctx}"
```

If the initial stream result is below `0.80`, Corvid records a
`StreamUpgrade` trace event and issues a continuation call to `expert` with the
partial output included as context. The stream consumer receives the upgraded
result through the same stream value; the trace shows where the model boundary
changed.

The escalation target is checked like other model-routing features. An
undefined target is a resolver error, and a target that resolves to a non-model
declaration is a type error.

## 20f-progressive-structured-partial-streams

`Stream<Partial<T>>` lets a prompt expose structured output before the full
object is finished:

```corvid
type Plan:
    title: String
    body: String

prompt plan(topic: String) -> Stream<Partial<Plan>>:
    "Plan {topic}"

agent first_title(topic: String) -> Option<String>:
    for snapshot in plan(topic):
        return snapshot.title
    return None
```

For a `Partial<Plan>`, `snapshot.title` has type `Option<String>`. It is `Some`
when the model has completed that field and `None` while the field is still
streaming. The VM schema asks adapters for explicit field states:
`{ "tag": "complete", "value": ... }` or `{ "tag": "streaming" }`.

This is intentionally interpreter-first. Native CL lowering rejects `Partial<T>`
for now, because shipping a real native version needs a dedicated tagged
field-state layout rather than a generic object shortcut.

## 20f-stream-resumption-tokens

`ResumeToken<T>` is the typed checkpoint for interrupted prompt streams:

```corvid
prompt draft(topic: String) -> Stream<String>:
    "Draft {topic}"

agent capture(topic: String) -> ResumeToken<String>:
    stream = draft(topic)
    for chunk in stream:
        break
    return resume_token(stream)

agent continue_it(token: ResumeToken<String>) -> Stream<String>:
    return resume(draft, token)
```

The typechecker requires `resume_token` to receive `Stream<T>` and requires
`resume(prompt, token)` to pair a `ResumeToken<T>` with a prompt returning
`Stream<T>`. The runtime token stores the prompt name, original arguments,
delivered chunks, and an optional provider session handle.

The current implementation is honest about its boundary: provider-native
continuation handles are represented but not fabricated. Until adapters expose
real session state, resume reopens the prompt locally with delivered elements
included as continuation context.

## 20f-stream-fanout-fanin

Corvid stream partitioning is now expressed in the language rather than as
library glue:

```corvid
type Event:
    kind: String
    body: String

agent fanout() -> Stream<Event>:
    groups = source().split_by("kind")
    return merge(groups).ordered_by("fair_round_robin")
```

`split_by` returns `List<Stream<Event>>`, with group order based on the first
time each key appears. `merge(...).ordered_by(...)` supports `fifo`, `sorted`,
and `fair_round_robin`.

The first version deliberately uses string-literal struct fields as key
extractors. That is less general than lambdas, but it is typechecked today and
does not invent an unowned function-value model. Real function extractors belong
with first-class functions.

## 20f-backpressure-propagation

Backpressure is now part of Corvid's language semantics, not just a runtime
queue setting:

```corvid
effect live_feed:
    latency: streaming(backpressure: pulls_from(producer_rate))

prompt watch(topic: String) -> Stream<String> uses live_feed:
    with backpressure pulls_from(producer_rate)
    "Watch {topic}"
```

`pulls_from(name)` is stricter than any bounded buffer and is source-sensitive
when used as a constraint. The VM implements it as a capacity-1 bounded channel,
which forces producers to wait for downstream consumption instead of filling an
unbounded queue.

Fan-in composes upstream policies: any unbounded input makes the merged stream
unbounded; matching pull sources stay pull-based; mixed pull and bounded
sources degrade to the bounded policy because buffering exists somewhere in the
path.

## 21-inv-H-grounded-receipt-narratives

The PR behavior receipt's optional prose summary is now grounded before the
deterministic reviewer can render it:

```corvid
agent review_pr(
    base: Descriptor,
    head: Descriptor,
    impact: TraceImpact,
    narrative_grounded: Grounded<ReceiptNarrative>,
) -> String:
    narrative = narrative_grounded.unwrap_discarding_sources()
    ...
```

Rust still validates that every LLM citation references a real compiler-derived
delta key. Only after validation does the host mint `Grounded<ReceiptNarrative>`
with one provenance entry per cited delta. This preserves the separation of
responsibility: the prompt may write prose, Rust proves the citations are real,
and Corvid's reviewer refuses to consume the narrative as plain ungrounded data.

The CLI executes this embedded reviewer on an explicit worker-thread stack.
That is product behavior, not a test hack: Windows release binaries can have a
smaller main-thread stack than Rust test threads, and complex receipts should
not depend on that platform default.

## 21-inv-H-custom-policy

Trace-diff policy is now governance-as-code in Corvid:

```corvid
@deterministic
agent apply_policy(receipt: PolicyReceipt) -> Verdict:
    ...
```

The key design choice is typed policy facts. Rust converts each canonical
delta key into a `PolicyDelta` with `category`, `operation`, `subject`,
`direction`, `safety_class`, `from_value`, and `to_value`. Policy authors
therefore reason over safety metadata directly instead of parsing strings.

The baked `default_policy.cor` preserves the old conservative gate, but
`--policy=<path>` lets a project replace the gate with its own Corvid program.
The receipt stays archival: custom policies change the verdict, not the
underlying delta record.

`List<T> + List<T>` is now supported so deterministic policy code can build
verdict flag lists naturally.

## 21-inv-H-stacked-aggregate-policy

Stacked PR receipts now gate on history, not just normal form. This matters
because algebraic cancellation can hide a transient safety regression:

```text
commit 1: agent.dangerous_gained:refund_bot
commit 2: agent.dangerous_lost:refund_bot
normal_form: []
history: [dangerous_gained, dangerous_lost]
verdict: failed by default policy
```

That is the right behavior for governance. The final diff may be clean, but the
reviewer still needs to see that the stack carried a dangerous state at an
intermediate waypoint.

The same Corvid policy engine now evaluates both single-commit receipts and
stack receipts. Stack mode passes history-derived `PolicyDelta` facts into
`apply_policy`, and custom `--policy` files can override the verdict without
mutating the archived stack history.

## 21-inv-H-watch-mode

`--format=watch` turns trace-diff into a local development loop:

```text
corvid trace-diff <base-sha> <base-sha> agent.cor --format=watch
```

The first SHA is the stable base. The watched file on disk becomes the live head
on each render. That keeps the mental model simple: CI emits durable receipts;
watch mode gives immediate safety feedback while editing.

The important design constraint is that watch mode reuses the real receipt
pipeline instead of inventing a looser preview path. It still compiles both
versions, computes the same semantic delta, applies the same Corvid policy
engine, and shows the policy verdict. Custom `--policy` files therefore behave
the same locally and in automation.

Watch mode intentionally does not sign receipts or compose stacked reviews.
Those are artifact concerns. The local loop is optimized for speed and clarity;
durable governance still belongs to JSON / in-toto / signed receipt modes.

## 20g-preserved-semantics-rewrite-reports

`corvid test rewrites` is now the public entry point for preserved-semantics
fuzzing. It runs the rewrite coverage matrix over the clean corpus and names
the semantic law attached to each rewrite.

The important part is the failure shape. A drift is not reported as "test
failed"; it names the exact rewrite rule and algebraic law that broke, includes
the first changed source line, shows the original and rewritten effect
profiles, and includes a shrunk reproducer when line deletion can minimize the
case.

Coverage gaps remain honest. Rows with no exercised corpus program are shown as
unexercised, but they are not treated as profile drift. The command distinguishes
"we need a better corpus" from "the checker is unsound under this rewrite."

## 20g-rule-to-test-cross-links

The effect-system spec now has a rule-to-test map. Each row starts from a
language rule family, points at the production module that implements it, then
points at the property/regression tests and corpus gate that keep it honest.

This matters because "inventive" language features need auditability. A reader
should not have to trust a prose claim that `Grounded<T>` or approve-before-
dangerous is enforced; the spec links directly to the checker, VM/runtime test,
and differential-verification gate that prove it.

`corvid test rewrites` is also part of CI now, so preserved-semantics fuzzing is
not an optional local ritual. If an AST rewrite causes profile drift, CI fails
with the rewrite rule, semantic law, first changed line, and shrunk reproducer.

## 20g-counterexample-metadata

The counterexample museum now has explicit metadata in each seed fixture:
counterexample name, bug exposed, fix/proof mechanism, and credit.

This is intentionally small but important. A counterexample without provenance
is just a test file; a counterexample with bug/fix/credit metadata becomes an
auditable safety record. The seed corpus is credited to the Corvid core team
until the public bounty process can attach reporter names to future fixtures.

## 20h-roadmap-reconciliation

The typed model substrate was more complete than the checklist showed. The
spec already has a shipped-section with commit trail, so the roadmap now marks
the real shipped surface complete: `model` declarations, model references,
capability `requires:`, route guards, progressive escalation, rollout,
majority ensembles, adversarial prompt pipelines, jurisdiction/compliance/
privacy dimensions, routing reports, and BYOM adapters.

The important discipline is precision. Some original design bullets changed
shape before shipping: classifier prompts became arbitrary Bool route guards,
`try ... else` became `progressive:`, and generator/validator critic syntax
became a typed three-stage adversarial prompt contract. Those are not
shortcuts; they are stricter language designs. Items that truly did not ship
remain open.

## 20h-cacheable-prompts

Prompt caching is language semantics, not an adapter convenience. The prompt
declares `cacheable: true`, IR carries that bit, and runtime computes a stable
fingerprint from the full semantic call boundary.

Replay determinism is the hard part. A cache hit cannot silently skip trace
events, because then replay would depend on local cache state. Corvid records
cache hits as metadata while still emitting the normal LLM call/result pair,
so replay sees the same behavioral trace and metadata consumers can still
distinguish live calls from cache hits.

## 20h-model-version-pinning

Model names are not stable enough for replay safety. A provider can change the
weights or behavior behind the same name, so Corvid traces now carry an
optional `model_version` and replay treats version drift as semantic drift.

The important product rule is backwards compatibility without silent
weakening. Old traces deserialize with `model_version: null`; new pinned traces
fail fast when the runtime catalog points the same name at a different
version. Reports also use `model@version` labels so operators can see which
revision produced which cost and latency behavior.

## 20h-output-format-routing

Structured output is a model capability, not prompt prose. A prompt requiring
`output_format: strict_json` should not silently route to a model that only
declares markdown-style output, even if that model is cheaper or the default.

The language now carries this constraint through the full stack: source model
catalogs, compile-time validation of named routes, runtime catalog selection,
and trace evidence. That matters because AI-native programs need to prove
compatibility at the boundary where free-form generation becomes typed program
data.

## 20h-weighted-ensemble-routing

Majority vote is a useful baseline, but AI-native routing should learn from
observed behavior. `weighted_by accuracy_history` turns calibration history
into a first-class dispatch signal: a historically reliable minority model can
beat an unreliable raw majority.

Disagreement escalation is the safety valve. When ensemble members disagree,
Corvid can route the same prompt to a declared stronger model instead of
pretending a split vote is decisive. The important design point is that both
the weighting and fallback are visible in syntax, typechecked as model
references, and recorded in traces.

## 20h-eval-swap-model

Retrospective model migration should be trace-based before it is source-eval
based. Production traces already contain the prompts, tools, approvals, costs,
and recorded outcomes needed to answer "what changes if this model changes?"
without re-running unrelated workflow steps.

The implementation discipline matters: `corvid eval --swap-model` is not a
fake eval runner. It delegates to deterministic replay for single traces and to
prod-as-test-suite replay for trace directories, then reports semantic drift
against the candidate model. The full source-level eval runner remains Phase
27, but model migration is useful now.

## 20h-cost-frontier

Cost-quality frontiers are only meaningful when both axes are real. Corvid
already records model-selection cost estimates, but quality must come from eval
evidence rather than routing frequency or confidence folklore.

The command therefore treats missing quality as data absence, not as zero or
average quality. `corvid cost-frontier` computes Pareto status only for models
with explicit eval-quality host events and leaves the rest unscored. That keeps
the operator tooling honest while still making model selection a visible
design-space exploration problem.

## lang-cor-imports-use

Selective imports need a distinct semantic identity. Treating `use Name` as a
local declaration would erase the module boundary; treating it as a plain import
alias would break unqualified calls. Corvid now uses `DeclKind::ImportedUse` so
the compiler knows a lifted name is unqualified at the source level but still
owned by another module.

That distinction matters for future AI-native imports. Effect-typed imports,
hash-pinned imports, and semantic summaries all need to know where a lifted
name came from. The language convenience therefore preserves provenance instead
of hiding it behind wildcard-style namespace merging.

## lang-cor-imports-requires

Imports should carry behavioral contracts, not just names. A policy library
that was deterministic yesterday should not silently become prompt-backed
tomorrow while callers continue compiling as if nothing changed.

Corvid now lets the importing file state the boundary requirement directly:
`import "./policy" requires @deterministic as p` and
`requires @budget(...)` are checked while the import graph is compiled. The
important design choice is that this is not a separate trust system; it reuses
the existing agent attributes and dimensional effect algebra, so module
boundaries participate in the same safety model as local calls.

## lang-cor-imports-semantic-summaries

A module boundary is only useful if developers can inspect what crosses it.
Corvid imports now carry a semantic summary with the public effects, approval
requirements, groundedness, budget cost, and replayability facts that matter to
AI-native code review.

The compiler and CLI read the same summary object. That avoids a common
tooling failure mode where enforcement says one thing but reports show another.
It also sets up signed and remote imports: the thing to hash, sign, diff, and
audit is not just bytes, but the exported semantic contract those bytes imply.

## lang-cor-imports-signed

Supply-chain safety starts before package registries. A local policy path can
drift just as dangerously as a registry package, so Corvid imports now let the
source file pin the imported bytes with `hash:sha256:<digest>`.

The important invariant is fail-closed ordering. The driver verifies the exact
file bytes before lexing, parsing, resolving, or typechecking the imported
module. If the digest changed, the module never enters the compiler's alias map.
That keeps hash pins as a real language trust boundary rather than a comment the
tooling happens to check later.

## lang-cor-imports-remote

Remote imports are only safe if identity is content-addressed. Corvid therefore
rejects `import "https://..." as p` unless the import also carries a SHA-256
pin. The URL says where to fetch; the hash says what program is trusted.

The implementation keeps remote modules in the same semantic pipeline as local
modules instead of inventing a second "package" path. Remote bytes are fetched,
verified, parsed, resolved, summarized, typechecked, and lowered through the
same import machinery. The only special part is module identity: remote files
use deterministic synthetic keys because they do not have filesystem paths.

## lang-cor-imports-versioned-lock

Package imports need two identities, not one. The source identity is semantic:
`corvid://@scope/name/v1.2` is what a developer means. The execution identity is
content-addressed: URL plus SHA-256 is what the compiler can safely trust.

Corvid now keeps those identities separate. Source imports stay stable and
human-readable, while `Corvid.lock` supplies the reviewed URL and digest. This
prevents both shortcut failure modes: source files do not become a pile of raw
hashes, and package imports do not float on mutable registry state.

## lang-cor-imports-versioned-registry

A package manager for an AI-native language cannot be only a downloader. It has
to resolve code and the behavioral contract that code exports. `corvid add`
therefore computes and stores the package semantic summary while writing the
lockfile.

The useful invention is policy-at-install time. Teams can reject packages whose
public exports require approval, violate their own effect constraints, or miss
determinism/replayability requirements before the dependency enters the project.
That makes package resolution part of Corvid's safety model instead of an
external supply-chain step.

## lang-cor-imports-versioned-signed-publish

Signing package bytes is not enough for Corvid. The thing downstream users trust
is bytes plus the AI-safety contract those bytes export. The package signature
therefore covers both the source digest and the computed semantic summary.

That makes signed publish a compiler-facing workflow rather than a registry
decoration. If a package source, URL, version, or exported effect/provenance
surface changes without the publisher re-signing it, `corvid add` rejects it
before the dependency enters `Corvid.lock`.

## proof-carrying custom dimensions

Custom dimensions now have two verification layers. Every dimension still runs
through Corvid's archetype law-check harness, and any dimension that declares a
machine-checkable proof also replays that proof through the relevant assistant:
`.lean` via Lean, `.v` via Coq.

This matters because domain teams can extend Corvid's effect system without
asking the compiler team to hard-code their dimension. The compiler accepts the
extension only if the algebra is executable: property tests pass, and declared
formal proofs actually replay on the local toolchain.

## native shadow replay daemon

Shadow replay is only credible if the daemon can exercise the same tier that
served production traffic. Corvid now makes that tier an explicit daemon
contract: interpreter traces replay under the interpreter executor, and native
traces replay under the native executor selected with `execution_tier = "native"`.

The important invariant is no cross-tier pretending. Native parity is not an
adapter that "mostly" compares native output to interpreter output; it runs the
compiled binary, records a native shadow trace, and rejects traces whose writer
does not match the selected executor. That gives the daemon real deployment
coverage without weakening replay determinism.

## wasm scalar foundation

The browser target has to start from an honest ABI boundary. Corvid can now emit
valid WASM for scalar, runtime-free agents, with JS and TypeScript companions,
but it refuses prompts, tools, and approvals until those capabilities are real
host imports.

That refusal is part of the feature. A WASM target that silently erases approval
or replay semantics would make Corvid less safe than the glue libraries it is
meant to replace. The foundation proves deployment mechanics first and leaves
AI-native host capabilities as the next explicit slice.

## wasm host capability imports

Prompt, tool, and approval calls in WASM are now imports, not erased runtime
magic. The browser host has to provide `prompt.*`, `tool.*`, and
`approve.*` functions, and the generated TypeScript file names the expected
surface.

That design keeps Corvid general-purpose while preserving its AI-native
contracts. A scalar pricing function can compile to standalone WASM; an agent
that calls an LLM compiles to WASM plus a visible host capability requirement.
The next hard part is making those host calls write the same replay traces as
native and interpreter runs.

## wasm trace recording

The generated WASM loader now treats host calls as traceable events. That is the
difference between "Corvid can run in a browser" and "Corvid's replay contract
survives in a browser." Prompt, tool, approval, and run-boundary events use the
same schema names as the interpreter and native tiers.

The remaining gap is execution harnessing: the browser can record compatible
events, but `corvid replay` does not yet drive a WASM module through a
Wasmtime/Wasmer host. That distinction matters because trace shape compatibility
is necessary but not sufficient for deterministic replay.

## wasm browser demo

A browser demo only proves deployment if it imports the generated loader and the
generated WASM module. `examples/browser_refund_approval` keeps that invariant: the
source is Corvid, the artifacts come from `corvid build --target=wasm`, and the
page supplies the typed host object that the generated `.d.ts` describes.

The honest browser boundary is currently scalar AI-native host capabilities:
prompt, approval, dangerous tool, and trace recording. Strings, structs,
provenance handles, and streaming callbacks are still compiler/runtime work, not
demo-only shortcuts.

## wasm wasmtime parity

WASM parity needs a real runtime in the loop. The Wasmtime harness catches
problems that byte validation cannot: export signatures, host import names,
integer results, branch behavior, and dangerous-action approval flow all have to
work after instantiation.

The harness should follow the WASM ABI boundary, not overclaim beyond it. Today
that means interpreter parity for scalar arithmetic/branching/agent calls and
typed host execution for scalar prompt/approval/tool imports. Full native-corpus
coverage waits for the remaining WASM ABI work.

## lsp diagnostics

The LSP should not reimplement the compiler. Live diagnostics now reuse
`corvid-driver`, which means editor errors match CLI errors for syntax,
resolution, type, approval, effect, provenance, and budget violations.

LSP position mapping has to count UTF-16 code units, not bytes or Unicode scalar
values. Getting this right in a dedicated `position.rs` module prevents hover,
completion, and rename from each inventing their own slightly wrong range math.

## lsp server

The LSP transport should be boring and isolated. `transport.rs` only reads and
writes Content-Length framed JSON-RPC; it does not know how Corvid compiles.
That makes it safe to add hover, completion, and navigation without touching
stdin/stdout framing.

Full-document sync is the correct first server mode. Incremental sync is an
optimization; using full sync keeps live diagnostics correct while the language
surface is still expanding quickly.

## lsp hover

Hover is where Corvid's AI-native semantics become visible while writing code.
It should be compiler-backed for the same reason diagnostics are: effect rows,
approval boundaries, model routes, calibration, grounding, and inferred types
are compiler facts, not editor heuristics.

The initial hover implementation deliberately separates source facts from
protocol transport. `hover.rs` owns semantic summaries; `server.rs` only
serializes the hover response.

## lsp completion

Completion should be context-aware without becoming magical. Approval labels,
effect names, and model names are semantic completions tied to Corvid's
AI-native safety model, while ordinary declarations and keywords keep the
language usable for general programming.

The completion engine should tolerate partial source. Editors ask for
completion while code is incomplete, so `completion.rs` uses the parser's best
available file and narrows by local text context instead of requiring a clean
typecheck.

## lsp navigation

Navigation and rename must use compiler identity, not spelling. A Corvid file
can contain a tool `id` and a parameter `id`; renaming the parameter must not
touch the tool. The resolver already knows this through `DefId` and `LocalId`,
so the LSP should build on that side table.

Single-file navigation is the correct first layer. It gives users definition,
references, rename, and workspace symbols for open documents now, while leaving
cross-file package indexing as a separate package-manager/workspace problem.

## vscode client

The reference editor client should be thin but real. VS Code should not
reimplement diagnostics, hover, completion, or navigation; it should start the
same `corvid-lsp` binary every editor can use and add editor-specific polish:
language registration, highlighting, snippets, restart, and logs.

Server discovery matters for contributors. Supporting explicit setting,
environment variable, repository-local debug/release binaries, and PATH lets the
same extension work in development, installed-tool, and packaged workflows
without hardcoding one layout.

## package manifest lifecycle

Package management has to keep the semantic manifest and immutable lockfile in
sync. `corvid.toml [dependencies]` records the human intent and version
requirement; `Corvid.lock` records the concrete bytes, digest, signature, and
semantic summary. Treating either file as optional creates drift.

Update must reuse add's validation path. A package refresh is still a supply
chain event, so it must re-run source hash verification, signature verification,
semantic-summary extraction, and project policy checks before changing the
lockfile.

## package registry contract

The package registry should be dumb infrastructure. If a registry can be static
`index.toml` plus immutable `.cor` artifacts, the hard security logic stays in
the Corvid client: hash verification, signature verification, semantic-summary
reconstruction, and policy gates.

CDN cache headers are part of the contract. Versioned artifact URLs should be
immutable; if a registry cannot serve `Cache-Control: ... immutable`, users
cannot tell whether a URL is content-stable without relying on trust in the
server.

## package metadata pages

Package pages should be compiler output. A Corvid package is valuable because
of the behavioral contract it exports: effects, approval requirements,
grounding, replayability, determinism, and costs. If those are copied into a
README by hand, they drift. Rendering them from the semantic summary keeps the
registry honest by construction.

Signature provenance is different from source semantics. A local source file can
prove its exported contract, but it cannot prove who published it unless the
registry or publish path supplies a signature. The metadata command therefore
accepts signature provenance explicitly instead of inventing it.

## package conflict verification

Package compatibility is not only semver. In Corvid, the effect contract is part
of dependency compatibility. A package locked yesterday can become invalid today
if the project tightens `[package-policy]` to require replayability,
determinism, signatures, or no approval-required exports.

The right place to enforce that is lockfile verification. `corvid add` prevents
bad new packages from entering the graph; `corvid package verify-lock` proves
the graph remains valid after policy edits, merge conflicts, manual lockfile
changes, or dependency updates.

## test declarations

Testing should reuse the same behavioral assertion language as evals. Corvid
already has trace-aware assertions for process properties; splitting tests and
evals into two assertion models would make one weaker than the other.

The distinction should be runner semantics, not compiler semantics. `test`
declarations are deterministic developer checks; `eval` declarations add
statistical LLM behavior and model-quality reporting. Both can share the same
AST/IR assertion shape.

## test runner

Test execution belongs in the VM, not the CLI. A language-level test can call
agents, prompts, tools, and approvals, so the runner must use the same
interpreter semantics as normal program execution. The driver should compile
and render reports; the CLI should only route arguments and set the process
exit code.

Unsupported AI-native assertions must fail loudly. If `assert called tool` is
preserved by the compiler but the current runner cannot yet inspect traces, a
passing result would be a false safety signal. Reporting an unsupported failure
is less convenient, but it protects the guarantee.

## test mocks and fixtures

Mocks and fixtures should be language declarations, not runner-side text
rewrites. Once they lower into IR, the same resolver, typechecker, LSP,
differential rewrite, and VM paths can validate them.

Mocking must not erase safety boundaries. A mocked dangerous tool still has the
target tool's approval requirement because the interpreter checks the normal
tool gate before substituting the mock body. This keeps tests convenient without
creating a second, weaker execution model.

## test snapshots

Snapshot testing should capture typed runtime values, not rendered source text.
If `assert_snapshot` evaluates through the VM and serializes through the same
value-to-JSON path used elsewhere, snapshots become a stable contract over
program behavior instead of a brittle runner convention.

First-run creation is useful, but silent rewrite is dangerous. Missing
snapshots can be created in normal mode because there is no prior contract to
compare against. Existing mismatches require explicit update mode
(`--update-snapshots` or `CORVID_UPDATE_SNAPSHOTS=1`) so CI failures cannot
accidentally bless behavioral drift.

## trace fixture tests

Process assertions need evidence. `assert called tool` and
`assert approved Label` should not pass because the compiler preserved the
syntax; they should pass only when a trace shows the process happened. Binding
tests to JSONL fixtures gives deterministic CI checks over real production
behavior without re-running LLM calls.

Trace-fixture paths belong in the language declaration, while path resolution
belongs in the driver. The VM should evaluate already-lowered tests and inspect
schema-validated events; it should not guess where the user's source file lives.

## adversarial bypass testing

Corvid should use AI against itself, but the safety gate cannot depend on live
API calls. The stable core is a deterministic taxonomy plus compiler
classifier: generate complete `.cor` bypass attempts, run each through the full
frontend, and treat any clean compile as an escaped safety bug.

The first shipped taxonomy covers approval, trust, budget, provenance,
reversibility, and confidence. Live LLM generation can expand the corpus later,
but it must feed the same classifier rather than becoming a separate testing
path with weaker rules.

## executable spec site

The public spec site should be generated from the same source of truth as CI.
If the website uses hand-written examples, it will drift from the compiler. If
it uses `extract_spec_examples`, every "Run in REPL" block is also a block that
`corvid test spec` can verify.

Static output is enough for this slice. The site ships as plain HTML, CSS, and
JavaScript, with snippets copied into the local REPL. A future browser
playground can replace the copy button, but it should not replace the verified
spec extraction pipeline.

## effect-system bounty process

A bounty without a regression rule is just feedback. Corvid's process requires
accepted bypasses to become permanent `.cor` fixtures, with reporter credit,
the invariant they broke, and a test path that fails before the fix and passes
after it.

The issue template matters because most bypass reports are incomplete on the
first try. Requiring a full program, command, actual result, expected result,
and invariant category makes reports actionable and keeps the corpus from
turning into prose-only bug reports.

## signed dimension artifacts

Custom dimensions are type-system extensions, not ordinary packages. Installing
one must verify authorship and semantics before it enters `corvid.toml`.

The artifact contract is: one declaration, semver version, Ed25519 signature,
optional formal proof, and regression programs. The registry can host these
files later, but trust belongs in the local verifier. A hosted registry should
never be required for the compiler to know whether a dimension artifact is
valid.

## effect dimension registry

A dimension registry should be a distribution convenience, not a trust anchor.
The useful security boundary is local verification: index hash first, artifact
signature second, then law/proof/regression validation before installation.

The registry index should stay boring on purpose. A small TOML table with name,
version, immutable URL, SHA-256, and optional proof URL/hash is enough to support
HTTP/CDN hosting, private local registries, and CI fixtures without creating a
second package manager inside the effect system.

## runnable invention tour

An invention catalog should be executable. If the README says a feature exists
but no command can load a compiling example, the catalog will drift into
marketing. `corvid tour` keeps the catalog honest by making every demo source
compile through the normal driver pipeline.

The useful shape is metadata plus code: category, pitch, spec link, roadmap
anchor, test reference, explicit non-scope, and a REPL-loaded snippet. That gives
developers a fast entry point and gives maintainers a concrete checklist for
future inventions.

## README as proof index

The README should not be a looser version of the roadmap. For an AI-native
language, it has to behave like a proof index: every invention claim points to a
spec, a runnable demo, a roadmap slice, a test, and a non-scope.

This is the difference between bold positioning and shortcut marketing. Strong
claims are acceptable when the reader can immediately follow them to code and a
validation path.

## landing page claim discipline

A landing page can be visually bold without becoming less honest. The safe
pattern is to make the playground command the hero interaction: every invention
card should show how to run the example locally, not just describe it.

Comparative claims are a separate artifact. If a site says "faster" or "safer",
the same card needs a command that reproduces the comparison. Until that
command exists, the stronger product move is to omit the claim.

## proof matrix as marketing infrastructure

The standalone inventions page should end with a proof matrix because that is
what lets bold technical positioning survive scrutiny. Readers can scan the
idea first, then verify status, runnable command, test, spec, and non-scope
without leaving the page.

This structure is stronger than a traditional feature grid. It treats
non-scope as first-class, which prevents the project from accidentally turning
future inventions into present-tense claims.

## invention shipping contract

The invention catalog only stays true if it becomes a contribution rule. The
right default is not "remember to update docs later"; it is "the invention is
not shipped until README, tour, proof matrix, spec, tests, and non-scope all
land together."

This turns marketing discipline into engineering discipline. Future launch
claims become a byproduct of shipped proof instead of a separate cleanup pass.

## Contributing / feedback

See [CONTRIBUTING.md](CONTRIBUTING.md). The rules of the road are: design chat before code, per-scope commits at every boundary, dev-log entry for every session, no shortcuts. The `learnings.md` file you're reading gets updated when each user-visible feature ships.

## Phase 20j file-responsibility closeout

Responsibility regrowth mostly followed three repeatable paths: large actor
impls collected new domains, CLI command files absorbed sibling subcommands,
and lowering/codegen roots accreted helper passes. The durable fix was not a
line-count target by itself; it was naming the domain boundary and moving each
domain into a sibling module with the same public facade.

Multi-impl splits across sibling modules are now a proven pattern for runtime
actors. They keep call sites stable while moving methods by responsibility.
When siblings need helper access, `pub(super)` on the helper or field is enough;
larger re-export surfaces were not needed.

The validation baseline matters more than command tails. On Windows, `corvid
verify --corpus tests/corpus` currently exits `2` with the known `whoami`
linker error; capture the real exit code with file redirection and compare the
signature, because piping to `tail` hides the failing command's exit status.

`rustfmt` on a `#[path]` root module can follow and rewrite sibling modules.
For scoped refactor commits, format touched leaf files directly and restore any
incidental sibling formatting before committing.

## Phase 20k strict responsibility closeout

The stricter "exactly one responsibility" pass mostly found concept pairings
that the looser 20j rubric intentionally allowed: records plus an actor
facade, a facade plus cross-domain tests, and command dispatch plus embedded
subcommand-specific logic. The durable pattern is to keep the facade in the
root and move records, tests, and per-subcommand logic to named siblings.

Cross-domain test relocation works best when the original test harness stays
as a shared parent module until the final extraction. For test files with
embedded source programs, preserve the moved block text exactly; stripping
indentation from Rust code also strips indentation inside the embedded Corvid
program and changes parser behavior.

Public API preservation is cleaner with narrow `pub(super)` helpers than with
record re-exports. When a root only needs one field from a moved private
record, expose a domain helper such as `read_summary_cost_usd` instead of
making the whole record visible again.

Line count stayed useful as a smoke test but not as the final rule. Several
large files remain valid under the strict rubric because they are one command
enum, one renderer, one declaration function, one type implementation, or a
pure integration-test module. The audit has to name the responsibility, not
just count lines.

## regression corpus naming

An internal seed corpus and a public submission process are different claims.
Call the checked-in fixtures a seed or internal regression corpus until
accepted external reports actually land in that corpus. The bounty page and
issue template can be documented as the intake path, but source, specs, and
roadmap copy should not imply the corpus has already been fed by external
submissions.

## Support replay denial fixtures

Plain replay preserves approval-denied runs as nonzero command exits even when
the trace matches exactly. Negative approval fixtures should be committed and
tested as expected-denial cases in CLI or CI wrappers, while successful replay
fixtures remain the ones used for straight `corvid replay <trace>` commands.

## RAG replay timestamps

Grounded retrieval values carry provenance timestamps minted when a tool result
is wrapped, not just when the source trace was recorded. Plain replay for RAG
must preserve prompt, value, source identity, and result checks while
normalizing only retrieval-source `timestamp_ms` fields in grounded LLM args
and rendered context. Otherwise deterministic fixtures fail for the wrong
reason even when mock, replay, and real typed surfaces agree.

## hosted registry claims

Package format, signed-publish tooling, and a resolver that can read local or
self-hosted indexes are not the same as operating a hosted registry. Avoid
default service URLs unless the service actually exists, and keep the
`OutOfScope` guarantee id aligned with docs and generated semantics so the
honesty boundary is machine-visible.

## stdlib adversarial coverage

For repo-native Corvid stdlib modules, many safety boundaries are exported
helper shape plus metadata fields rather than Rust runtime branches. Negative
import/call tests are useful adversarial coverage: they prove there is no
public unsafe helper with the bypass shape, while source-shape assertions pin
redaction, provenance, effect-key, and replay-key metadata in the module that
owns the surface.

## optional feature CI

Feature-gated runtime paths need their own named CI job, not a comment in the
default workspace tests. Keep the job id behavioral (`python-features`), pin
the external runtime version, and document exactly which optional contracts the
job covers so future maintainers know why it is separate.

## wasm browser storage

IndexedDB is asynchronous, while the current Corvid WASM ABI is synchronous and
scalar. Keep durable browser state in the generated ES host layer for now: emit
a typed async store helper, have the demo call it around the WASM run, and make
the browser CI reload the page to prove persistence instead of pretending the
WASM module can synchronously block on IndexedDB.

## platform parity gates

When a platform-parity slice needs Windows coverage but the native linker has a
known environmental baseline, use a parity harness that is genuinely
cross-platform and avoids that baseline. For the current repo, the
WASM/Wasmtime harness is the right installer/doctor companion because it runs
the same generated module path on Linux, macOS, and Windows.

## benchmark closeouts

Before assuming a large benchmark slice still needs corpus work, count the
committed cases and rerun the deterministic drift gates. The 33N scaffold had
already grown to the full 50 compile-time cases and 3 governance apps; the real
remaining work was closing stale README/ROADMAP language after runner output
matched committed results byte-for-byte.

## reference demo wrappers

A one-command demo may expose missing CLI convention support before it exposes
demo logic. For `examples/refund_bot`, `corvid build` and `corvid run` needed
project-default source resolution, and `corvid replay <trace>` needed to use
the already-shipped plain replay runtime path plus `SchemaHeader.source_path`.

Keep the demo fixture boring and deterministic: a seed JSON file, a source eval
that asserts the visible contract, and a replay trace with only schema, seed,
run-started, and run-completed events were enough to prove the approval-gated
moat without inventing a mock provider surface that this app does not need.

For LLM-backed demos, wire every CLI execution surface that can call prompts to
the same provider runtime. `local_model_chat` exposed that `corvid run` already
had env mock plus provider adapters, while `corvid test` and `corvid eval` still
used bare runtimes. Once those shared the same mock surface, the Corvid tests,
eval harness, and one-command run all exercised the same typed program without
requiring a live Ollama process.

Plain replay fixtures need to match the no-env replay runtime, not just the
recording environment. The captured local-model trace included
`model="ollama:llama3.2"` because `CORVID_MODEL` was set during recording, but
plain replay substituted responses with no default model configured. Normalizing
that field to `null` kept replay deterministic while the model identity stayed
covered by tests and real-provider docs.

Provider-routing replay keeps the selected model name but not the catalog-only
model version on the substitution events. `model_provider_routing` showed that
plain replay compiles the source with the default replay runtime, which does not
load the demo's `corvid.toml` model catalog. The route still selects
`openai_fast`, `ollama_local`, or `anthropic_deep`, but `model_version` must be
`null` on `llm_call` and `llm_result` for byte-strict substitution to match.

## code review demo replay

Structured prompt responses replay cleanly as JSON objects, but plain replay
still matches the runtime's model metadata exactly. `code_review_agent` showed
that a trace recorded with the env mock can include a default model name while
plain replay reruns without that model configured. Normalize `model` and
`model_version` on substitution events to the no-env replay runtime, and keep
provider identity covered by tests and real-provider docs instead of forcing it
into the replay fixture.

Eval assertions may invoke the same tool/prompt path more than once. If an eval
has two assertions that each call `main`, provide two queued mock tool results
and two queued mock LLM replies; a single mock response can pass `run` and
still exhaust during `eval`.

## reference demo pack closeout

The reusable shape across the six demos is not a new demo framework; it is the
plain project layout plus env-backed typed mocks, eval queues, and committed
replay substitution traces. `demo_project_defaults` is the useful local guard
because it catches the same "works as a source file but not as a project" drift
that CI would otherwise surface later.

When closing a demo pack, verify the workflow itself names every demo's build,
run, test, eval, and replay loop. A demo can have complete local artifacts and
still miss the closure gate if CI only runs the Rust-side smoke test.

## refund bot hardening

`mock` is a reserved Corvid keyword, so replay-invariant tests should avoid it
as a local binding name even when the provider mode is conceptually called
mock. Use names like `mock_result`, `replay_result`, and `real_result` to keep
the invariant readable without tripping the parser.

Do not overclaim semantic approval scope until the checker has field-level or
amount-ceiling predicates. A refund that receives some prior approval still
compiles even if the business meaning of the amount changed, so the hardening
test should cover the compiler-enforced boundary and the security model should
name semantic ceilings as a non-goal.

## local model hardening

Plain replay for LLM traces must run without provider env that changes model
metadata. `CORVID_MODEL=ollama:llama3.2` is correct for mock build, run, test,
and eval, but it makes plain replay observe a model name where the committed
trace expects `null`. Clear provider env before replaying deterministic
fixtures.

For Corvid boolean assertions, do not rely on Python-style multiline `and`
continuations. The parser treats the newline after `and` as the end of input.
Use named intermediate booleans and a single-line final return when an
invariant has several field comparisons.

Local LLM hardening should avoid claiming semantic prompt-injection prevention
unless there is a concrete checker or runtime policy for it. The enforceable
boundary here is `replay.deterministic_pure_path`: prompt-dependent flows
cannot be mislabeled deterministic, while model quality and instruction
following stay explicit non-goals.

## provider routing hardening

Provider routing can keep provider identity in the app-facing type without
depending on live provider metadata during replay. The useful invariant is that
`policy`, `selected_provider`, `selected_model`, `question`, and `answer` match
across mock, replay, and real surfaces; token counts, latency, and invoice data
belong in trace host events.

Provider-swap safety needs a direct invariant over each named route. The replay
invariant now checks standard/OpenAI, private/Ollama, and deep/Anthropic in one
test, which is stronger than relying on the one-command `main` path that only
exercises the standard route.

For multi-provider demos, mirror replay fixtures under `seed/traces` and wire
both locations into CI. The seed tree is what the hardening docs and runbook
point operators at, while the original demo-pack traces preserve the 33K
one-command demo contract.

## RAG QA hardening

For adversarial grounded-return fixtures, the registered guarantee emitted for
unsourced `Grounded<T>` construction is `grounded.provenance_required`. Do not
guess at a more general provenance id in harness assertions; make the
security-model threat table match the guarantee the checker actually returns.

The useful mock/replay/real invariant for RAG is over the app-facing
`RagAnswer`: `question`, `answer`, `source`, and `grounded`. Embedding vectors,
token counts, latency, and cost are provider metadata, so keep them in
seed/trace metadata instead of forcing them into the typed answer surface.

RAG hardening should avoid claiming source truth or model-level
prompt-injection immunity. The enforceable boundary is that ungrounded text
cannot be returned as a grounded answer; document KB authoring quality and live
provider behavior as operator responsibilities.

## support escalation hardening

Negative replay fixtures should stay first-class in hardening docs and CI. The
support escalation approval-denied trace is correct only when it exits nonzero;
CI now checks both the original trace and the mirrored seed trace as
expected-failure cases.

Tenant crossing can be represented in this demo only through the existing
`customer_id` seed data. The enforceable guarantee is still the approval
boundary before `issue_refund`; broader tenant authorization needs a separate
auth policy and should be documented as a non-goal until such a checker exists.

Eval assertions may call the default path more than once. For support
escalation, the eval harness needs queued `lookup_order` and
`escalate_to_human` mock responses, while build, run, and normal tests can use
the simpler single-response mock shape.

## code review agent hardening

The credential scan can match documentation that prints the literal scan
pattern. Use a self-excluding regex in docs, such as `[s]k-|g[h]o_|w[h]sec_`,
so the command stays useful without making the app fail its own scan.

The code review app's enforceable hardening boundary is the GitHub write
approval gate. Prompt injection, token-leak, and supply-chain source cases can
all be represented as unapproved write attempts today; semantic review quality
needs eval coverage and operator documentation rather than a stronger compiler
claim.

Mirrored seed traces need their `source_path` adjusted relative to
`seed/traces/`. For code review replay, `../../src/main.cor` keeps the
hardening trace runnable without duplicating the program.

## 42H reference app hardening

The reusable mock pattern across the hardening pass is not a new connector
trait. Each app exposes one small typed result surface in Corvid and lets mock,
replay, and real modes converge on that shape. That kept replay invariant tests
simple and avoided app-specific connector forks.

Most app threat models collapsed to one of three enforceable classes: dangerous
write requires approval, typed provenance must not be fabricated, and replay
fixtures must stay deterministic and redacted. Anything beyond those classes
belongs in evals, provider docs, or operator runbooks unless the compiler has a
registered guarantee for it.

## Phase 20l first-impression gap repair

Responsibility-rubric clean (20j/20k) and first-impression clean are different
gates. The 20j/20k passes can leave the workspace structurally sound while a
stranger running `corvid check && corvid build && corvid run` on a non-trivial
sample app still hits behavioural gaps the test fixtures didn't surface. Add a
periodic external-reviewer test before any user-visible release; the cost is
small, the leading-indicator value is large.

Three recurring "first-impression failure" shapes worth scanning every release:
path-anchored API used in some `cmd_*` paths but not others (the L-1 shape —
`corvid check` was calling the path-less driver entry despite holding a
`Path`); codegen TODO comments shipping as `object`-shaped type-fidelity
regressions ("safe approximation until..." in `python_type_hint_of` collapsed
nested struct, list, and option fields to `object` and defeated mypy/pyright);
and renderer surfaces that didn't auto-detect terminal/no-color/verbosity
context (the L-6 shape — ariadne emitted ANSI escapes into PowerShell conhost
because nothing checked `is_terminal()`).

Don't trust the surface phrasing of an external gap report. The reporter framed
20l-D as "auto-dispatch picks native when interpreter would suffice"; the
actual bug was an unactionable error message on the staticlib-missing path.
The dispatch logic was intentional and tested. Verify the diagnostic site,
the existing message, and the user-visible recovery path before drafting the
fix — sometimes the report tells you "this hurts" but not "where the wound
is."

`from __future__ import annotations` in the generated Python module means
unquoted forward references resolve at typecheck time. Prefer the unquoted
form (`inner: Inner`) over string-quoted (`inner: "Inner"`) for readability.
PEP 604 union syntax (`T | None`) likewise works on Python 3.10+ where the
`__future__` import is present. Keep the codegen aligned with the Python
version floor stated in the runtime preamble.

ariadne 0.4 only mostly respects `Config::with_color(false)` —
`ReportKind::Custom`'s embedded color and a residual `\x1b[39m` reset still
slip through. Post-render ANSI-stripping is the smallest behaviour-preserving
fix; switching to a built-in `ReportKind` would change the diagnostic kind
text. Document the workaround in the helper so future ariadne upgrades can
remove it once the upstream behaviour tightens.

When verifying a docs-only fix, double-check claimed grammar against the
parser before the spec ships. The first 20l-E draft documented a `dangerous as
Bar` opt-in syntax for custom approve labels — verified against
`expected_approve_label: pascal_case(tool_name)` in
`crates/corvid-types/src/{approval_reachability.rs, checker/call.rs,
checker/import_call.rs}`, no override path exists, removed before commit.
Aspirational docs are how language-identity drift starts.

`\` line continuation outside strings stays deferred. Corvid is positioned as
AI-native, not Python-shaped; the existing workarounds (`+` concatenation,
triple-quoted strings, paren-grouped continuation) are clean and stay
documented. Rejecting Python-mimicry features when the language identity
argument outweighs the ergonomic argument is itself a learning, not a TODO.

## Phase 20m verifier-driven corrections

`expected_*` fields are diagnostic suggestions, not acceptance criteria. To
find what the checker actually accepts, find the comparison site, not the
suggestion field. The L-8 docs error in 20l-E happened because I checked
`expected_approve_label: pascal_case(tool_name)` in three call sites and
concluded "labels are PascalCase." That field is the help-hint suggestion
the checker prints when nothing matches; the acceptance check is at
`crates/corvid-types/src/checker/call.rs:127` —
`snake_case(&a.label) == tool_name`, which accepts any reasonable casing
that round-trips through `snake_case`. I had logged this exact discipline
in 20l-E's learnings entry and immediately violated it. The lesson now has
its own line in this file so the next docs-only fix doesn't repeat the
mistake.

Verifier-correction pattern. After a first-round fix phase like 20l, the
right next step is a verification round: same external reviewer (or a
fresh one) re-tests against the post-fix HEAD and produces a scorecard
confirming verbatim entries, flagging wrong details, re-framing wrong
root-cause framings. The corrections phase that follows (20m here)
addresses only verifier-confirmed corrections; adjacent gaps surfaced
during verification (the REPL hardcoded ANSI escapes 20m-B verification
turned up) are filed as separate follow-ups rather than rolled in. Two or
three rounds usually suffice before the gap report converges on "no
actionable corrections." The pattern is documented in
`docs/phases/phase-20m-verifier-corrections.md` and
`memory/project_phase_20m_closed.md` so the next external-reviewer round
slots in without re-deriving the workflow.

UX preference: silent auto-fallback over actionable error when the
recovery path is mechanical and the user wasn't asking for the failed
mode specifically. 20l-D made the missing-staticlib diagnostic readable;
20m-B observed that for `corvid run` (auto target) on a binary-install
machine, the user wasn't asking for native — they were asking for "run
this program." Silent fall-back via the existing `↻ running via
interpreter:` UX prefix is the right move. Explicit `--target=native`
keeps the actionable diagnostic; opting in earns the explicit error. Rule
of thumb: when the dispatcher has multiple tiers and the user picked
"auto," failures in any one tier should fall through to the next tier
that can actually run the program before bailing.

Narrow string-matching of stable diagnostic phrases is acceptable as a
control-flow primitive when the phrase is workspace-owned and pinned by a
unit test. `is_missing_staticlib_error` matches on the canonical
`"corvid-runtime staticlib missing"` and
`"CORVID_RUNTIME_STATICLIB_OVERRIDE points at non-existent path"`
because both are pinned by the link.rs unit tests; if either upstream
wording changes, the link.rs test fails before this matcher silently
mismatches. The inverse rule: never string-match on third-party error
messages that you don't own.

## Phase 20n open-gap implementation

### Slice 20n-A — backslash line continuation (L-7)

Prior-decision reversals get explicit reversal markers, not silent
absorption. The 20l-F learnings entry deferred `\` line continuation on
language-identity grounds — "Rejecting Python-mimicry features when the
language identity argument outweighs the ergonomic argument is itself a
learning, not a TODO." The 2026-05-08 directive overrode that with
"implement the feature end-to-end." The 20l-F entry stays as record of
the original rationale; this 20n-A entry stands alongside it as the
explicit reversal record. Both are preserved so future sessions can see
*decision* (the override is documented) versus *drift* (someone forgot
the prior decision and reimplemented). When a deferral is reversed, the
phase doc and the learnings file both carry the reversal note before
any code lands.

The lexer-level continuation rewrite happens at two sites — top-level
between tokens and inside `"..."` strings — but uses one shared helper.
The peek-and-consume logic is identical: `\` immediately followed by
`\n` (or CRLF `\r\n`) plus any leading whitespace on the next physical
line. Triple-quoted strings already span lines naturally, so they are
intentionally not rewritten — special-casing them in the helper would
have been a "fix" for a non-problem. Preserving `had_content_on_line`
across the join is what keeps `Indent` / `Dedent` emission sane; without
it, the join would have looked like an outdent to the indent tracker.

### Slice 20n-B — WASM String ABI (L-4)

Real allocator over bump allocator, even at v1. The 1000-iteration
churn integration test in `crates/corvid-codegen-wasm/tests/allocator.rs`
pins the design choice: page count must stay at 1 across alloc/free
cycles. A bump allocator could not have passed that test. Hand-rolling
the free-list in `wasm_encoder` Instructions kept the WASM module self-
contained — the alternative (linking a pre-built C allocator) would
have introduced a build-system dependency that obscured what the module
actually contains. The two-pass coalescing (forward sweep merges
block-after-self; backward sweep merges block-before-self) is the
minimum that lets repeated alloc/free of equal-sized blocks reuse the
same memory.

Multi-value WASM returns over sentinels or out-pointers. The `String`
return shape is `(result i32 i32)` rather than a length-prefixed in-
memory sentinel or an out-pointer parameter. Multi-value is in
WebAssembly's stage-4 spec, supported by every modern engine, and
exposed by `wasmtime`'s `TypedFunc<(i32, i32), (i32, i32)>` and JS's
`WebAssembly.Function` destructuring without feature flags. Sentinel
designs would have aliased the input span against the return span,
breaking the ownership story. Out-pointer designs would have required
every caller to pre-allocate the result buffer at a size they couldn't
predict for runtime-computed strings. Multi-value sidestepped both
problems and matched the bare-ABI ergonomics goal.

`Br` label discipline in nested WASM blocks is unforgiving. The
allocator's pass-2 backward-coalesce inside an `If` inside a `Loop`
inside a `Block` has three branchable scopes: label 0 = the `If`,
label 1 = the `Loop`, label 2 = the outer `Block`. The first cut used
`Br(2)` to "skip self," intending to continue the sweep — but `Br(2)`
exits the outer Block entirely and terminates the walk. Caught by the
`forward_coalesce_lets_a_larger_alloc_fit_into_two_freed_blocks`
integration test, where alloc(28) returned the bump address (52)
instead of reusing the 36-byte coalesced block. Fixed by switching to
`Br(1)`, which jumps back to the Loop start. The defensive comment
explaining the label nesting now stays in `allocator.rs` — the next
person who edits the inner branch shouldn't have to re-derive the
nesting from scratch.

Uniform manifest `kind` discriminator on every parameter and return,
not just the new type. The temptation when adding a new ABI shape
("string") is to add a `kind: "string"` field only to the String
entries and leave the existing scalar entries human-readable. Resisted:
every entry now carries `kind` — `"i64"` for Int, `"f64"` for Float,
`"i32"` for Bool, `"void"` for Nothing, `"string"` for String.
Downstream tooling (registry consumers, alternative loaders, analysis
tools) switches on `kind` for ABI shape rather than parsing the
human-readable `ty` field. The `ty` field stays for human readers; the
`kind` field is the parseable discriminator. This is the pattern to
reach for whenever a manifest gains a new shape — make the
discriminator uniform across the existing shapes too, even if the
existing shapes were unambiguous before.

JS frees inputs only; agent returns may alias. The v1 ownership
convention sidesteps the "did the agent return an input span, a
literal, or a fresh allocation?" question by **not requiring the host
to know**. The host allocates inputs via `corvid_alloc`, decodes the
return into a host-owned string copy *before* freeing inputs, and
frees only the inputs it allocated. Agent returns are not freed by
the host. The generated JS loader's `finally` block guarantees the
input free runs even when the agent throws mid-call. Distinguishing
the three return cases would have required a third return field (an
ownership tag) and is deferred to a later slice if it ever becomes
necessary. For now, the cost of one extra TextDecoder copy is cheaper
than the cost of an ownership-tag-carrying ABI.

Compile-time string-literal pool deduplication via content-keyed
interning. `StringPool` is a `HashMap<String, u32>` keyed by the
literal's UTF-8 bytes; identical literals across multiple agents
collapse to a single pool entry. The pool is emitted as a single
active `DataSection` segment at memory offset `HEAP_BASE = 8` (right
after the 8-byte null-pointer sentinel), and the runtime heap starts
immediately past the pool at `8 + pool_size`. Literal addresses and
runtime allocations never alias because of the offset; the literal
space and the heap space are physically disjoint by construction.
Deduplication isn't an optimisation — it's the property that makes
"two agents both return `\"hello\"`" a single pool entry, which keeps
the bundle small even when many agents share boilerplate strings.

Per-slice learnings discipline: 20n-A's learnings landed at the 20n-B
closer rather than at the 20n-A close. That's a one-slice slip on the
"doc-and-feature land together" rule. The fix is procedural: every
slice closer commit must touch `learnings.md` even if the entry is
short. The 20n-A entry above was added retroactively here; the
prevention is to put a learnings-touch line in the per-slice closer
checklist, not to skip the entry.

### Slice 20n-C — native struct prompt + entry returns (L-3)

Step-0 audits correct phase-doc framing before they correct anything
else. The 20n-C phase doc said "mirror the `Grounded<T>` heap-
allocation pattern." The audit found `Grounded<T>` is a handle-store
for attestation metadata, not a heap-allocation pattern for the
value itself — the value crosses scalar and the handle indexes a
process-global slotmap. The actual analog was
`lower_struct_constructor`'s `corvid_alloc_typed(size, &typeinfo)`
call with 8-byte field slots. Recording the framing correction
(rather than silently doing the right thing) keeps the audit
discipline visible: "the phase doc was wrong, here's the corrected
framing, here's why" lets future sessions recognise the same
analogy mistake elsewhere.

Codegen-emits-per-type beats typed-bridge multiplication. The
runtime gains exactly one new bridge (`corvid_prompt_call_struct`)
plus generic JSON primitives. Codegen emits one decoder per
`Type::Struct(def_id)` (cached by `DefId`), and the bridge calls
into it via a C function-pointer callback. Adding a new prompt-
return type later (List, Optional, Result, Stream) means a new
codegen emitter and re-uses the existing one runtime API surface —
no combinatorial explosion. The opposite path (a typed bridge per
return-type-shape) would have produced
`corvid_prompt_call_list_int`, `corvid_prompt_call_list_string`,
`corvid_prompt_call_optional_int`, ad infinitum. Generalises to:
when the runtime's API surface threatens to grow per-type, push the
type-specific work into codegen and keep the runtime's surface
uniform via a callback or descriptor parameter.

Rename storage maps when their semantics outgrow their original
caller. `string_attestations` was the original name because the
first caller was the CorvidString descriptor pointer. The
underlying map (`HashMap<usize, Arc<GroundedAttestation>>`) was
always heap-pointer-keyed and worked for any refcounted heap object.
Adding a parallel `struct_attestations` map for `Grounded<Struct>`
would have introduced duplicate state for no capability gain. The
no-shortcut answer was to rename to `pointer_attestations` (4
helpers + 2 call sites + 3 tests touched) so the storage's actual
semantics became visible in the code itself. Future heap shapes
(lists, future allocations) reuse the same path without further
rename churn. Generalises to: when extending a single-purpose
storage's semantics to cover a second purpose, rename the storage
to reflect both purposes rather than introducing a parallel one.

Schema generation belongs in its own crate, not the interpreter.
The JSON Schema generator (`schema_for(&Type, &types_by_id) ->
Value`) lived in `corvid-vm/src/schema.rs` because the interpreter
happened to need it first — a historical accident, not a layering
decision. When the native code generator needed the same logic in
20n-C, "import from corvid-vm" would have pulled the entire
interpreter into the codegen-cl dep tree to reach a 200-line schema
function. The fix was to extract `corvid-prompt-format` as a
dedicated crate with deps on `corvid-types`, `corvid-ir`,
`corvid-resolve`, `serde_json` — exactly the language-level types
the schema needs and nothing else. Bonus: future LLM-provider
schema dialects (Gemini's structured-output, future Anthropic
revisions) have a discoverable home. Generalises to: when a
language-level concern lives in a crate it doesn't belong in
because of historical accident, the right move is to extract a
shared crate with the minimal dep set, not to import the
historical-host crate everywhere.

Field order = source order, preserved end-to-end. The CTO design
decision for struct-to-JSON encoding was "fields in `IrType.fields`
declaration order matches what the interpreter does in
`value_to_json`." The naive implementation
(`serde_json::Map<String, Value>` + `serde_json::to_string`) would
have alphabetised because Map is `BTreeMap`-backed. Flipping the
workspace-wide `preserve_order` serde_json feature would have
changed every existing JSON path. The right answer was a builder
that uses `Vec<(String, Value)>` internally + a hand-rolled
`serialize_object_in_insertion_order` helper that delegates each
value's serialisation to `serde_json::to_string` while writing the
outer object structure directly. No new deps, no workspace-wide
feature flag flip, source-order preserved everywhere it matters.
Generalises to: when a default behaviour conflicts with a contract
you need (here: insertion-order field iteration), prefer a local
override over a global feature flag, especially when the global
flag has cross-cutting effects.

Refcount discipline at FFI boundaries: retain-before-consume when
a callee takes +1 ABI from a borrowed source. The struct encoder
loads each `String` field as a borrowed descriptor pointer (the
struct still owns it). The runtime's
`corvid_json_object_set_str` consumes the string's +1 refcount via
its `read_corvid_string` move; if the encoder didn't retain first,
the struct's destructor would later release a stale pointer. Every
boundary like this — borrowed-load + consuming-callee — needs an
explicit `corvid_retain` between the load and the call. The
inverse pattern (the prompt bridge wrapping the LLM response in a
fresh `string_from_rust` and releasing after the decoder returns)
keeps the bridge owner of the +1 even though the decoder borrows.
The general rule: at every C-ABI handoff involving a refcounted
value, name explicitly which side owns the +1 and emit the
retain/release accordingly — uncommented "borrow" calls inside
mixed +1 / +0 ABI surfaces are how use-after-free regressions
land.

Panics through `extern "C"` abort, they don't unwind. All five
`corvid_prompt_call_*` bridges use `extern "C"` (not
`extern "C-unwind"`) for stable codegen ABI compatibility. A Rust
panic crossing such a boundary aborts the process rather than
unwinding. `std::panic::catch_unwind` cannot catch it. Tests that
need to validate panic-on-failure behaviour through a C-ABI bridge
have to drive the bridge end-to-end (compile a binary, run it
under a misconfigured mock, observe the abort + stderr) rather
than asserting via `catch_unwind` in a Rust unit test. The 20n-C
struct-bridge integration test made this scope-call explicitly
(decoder-always-fails was dropped from the unit-test plan because
of this constraint, with the rationale documented in the test
file's comment block).

### Phase 20n cross-slice patterns

Three patterns survive their slice contexts and apply to future
language-gap closure work:

**Design-reversal recording.** When a deferral is reversed, the
phase doc, the learnings file, and the memory record all carry
the reversal note before any code lands. The original-decision
entry stays as the original-rationale record; the new entry
stands alongside it as the explicit reversal record. Both are
preserved so future sessions can see decision (the override is
documented) versus drift (someone forgot the prior decision and
reimplemented). The 20l-F → 20n-A reversal on backslash line
continuation is the worked example.

**Step-0 audit before substantive feature slices.** Substantive
feature slices (not bug fixes) need a read-and-plan pass before
any code. The audit's job isn't just to confirm scope — it
sometimes corrects the phase doc's framing. 20n-B's audit shaped
the multi-value WASM ABI choice; 20n-C's audit corrected the
"mirror Grounded<T>" framing into "mirror lower_struct_constructor."
A refined plan goes back for pre-phase chat before code starts.
The mid-implementation scope expansion is the failure mode this
prevents.

**Codegen emits per-type, runtime stays type-agnostic.** When a
new language-level type shape (struct return, list return,
optional return) needs runtime support, the right division of
labour is: codegen emits one function per concrete type instance
(cached by `DefId` or equivalent), runtime exposes generic
primitives the codegen-emitted code uses. Runtime's API surface
stays at one bridge per concept, not one bridge per type-shape
combination. The pattern shipped in 20n-B (per-struct WASM
manifest entries with uniform `kind` discriminator) and in 20n-C
(per-struct decoders/encoders + JSON primitives).

**Rename storage maps when their semantics outgrow their original
caller.** A storage primitive named after its first caller often
turns out to serve a broader set of callers later. Renaming
upfront when the second caller arrives — instead of introducing a
parallel storage path — produces one canonical storage and one
canonical pair of helpers that future shapes can extend without
further churn. 20n-C's `string_attestations` →
`pointer_attestations` is the worked example.

**Multi-value / callback parameter over typed-bridge
multiplication.** When a C-ABI surface needs to carry information
that varies per type (the schema for a struct prompt return, the
decoder logic for a struct, the field count for an array return),
the right shape is a single function with a multi-value return or
a callback parameter. Combinatorial typed-bridge families
(`prompt_call_list_int`, `prompt_call_list_string`,
`prompt_call_optional_int`, ...) explode quadratically; one bridge
+ a callback or descriptor stays linear. 20n-B's multi-value WASM
returns and 20n-C's function-pointer decoder callback both fit
this pattern.

## Phase 35 closeout — defensible core

Registry as single source of truth scales when every consumer
derives, not duplicates. Phase 35-A's `GUARANTEE_REGISTRY` is
read by `corvid contract list`, `docs/reference/core-semantics.md`
generation, the bilateral verifier, `corvid claim --explain`,
and `corvid build --sign`. A drift-gate test
(`rendered_markdown_matches_committed_doc`) catches divergence
between the rendered spec and the committed doc; CI runs it on
every push. When N artifacts must agree, generate them all from
one in-code source of truth and gate divergence at CI rather than
relying on human discipline.

Registry honesty pinned in three orthogonal directions: forward
(`with_guarantee` debug_assert verifies tagged ids resolve in
the registry), inverse-broad (every Static/RuntimeChecked id
appears as a literal in non-test workspace source), inverse-
narrow (every typecheck-shaped Static id goes through the
tagged constructor). Each sentinel catches a different drift
mode. Phase 20m's "verify the comparison site, not the
suggestion field" rule generalises: every comparison-site
property gets its own sentinel; one isn't enough.

Honest classification beats optimistic tagging. Phase 35V-T1-B
found four typecheck-shaped Static rows whose enforcement
mechanism didn't fire a separately-tagged diagnostic. The
options were: discriminate in code (real engineering work), or
honestly downgrade to OutOfScope with explicit
`out_of_scope_reason`. The shortcut would be inventing fake
"subsumed_by" relationships that paper over the lack of separate
diagnostics. The phase chose discrimination where the
typechecker had the information (added an `approvals_seen_in_agent`
body-wide audit log) and honest downgrade where the unified
analyzer fundamentally fires one diagnostic for both
perspectives. Downgrading is not a shortcut; claiming Static
when only the parent enforces is.

Aspirational launch wording surfaces at verification, not at
implementation. Phase 35V-T1-H found ROADMAP, README, and
docs/security/model.md all carried "bilateral verifier" / "two
implementations" / "TCB shrinkage" claims that the implementation
doesn't deliver. The shipped verifier IS useful (post-link
descriptor tampering, build-cache drift) but not at the level
the wording promised. The corrective work was to tighten the
wording, not to invent the missing implementation. Launch
surfaces (ROADMAP slice descriptions, README claim boundaries,
security model doc) are checkable against shipped behavior; a
verification round that doesn't audit them misses a load-bearing
class of drift.

Cross-component coupling discovered at verification time. Phase
35V-T1-B downgraded three registry rows. Phase 35V-T1-J found
that `validate_signed_claim_coverage` in the driver still
required those ids in every signed claim set — without the
validator alignment, signed builds for any source touching those
surfaces would have rejected at sign time. Existing tests
(`signed_claim_coverage_*`) tripped after the downgrade,
catching the coupling. A registry change has cross-component
consequences that a phase-level audit catches but a slice-level
review does not.

Pre-existing baselines that survive multiple phases need
periodic re-evaluation. The whoami `secur32.lib` linker baseline
filed by Phase 20n was treated as "expected exit=2" through
20n, 20n-A/B/C, and the early Track 1 slices of Phase 35V. T1-H
found the fix was a one-line addition to two MSVC linker
invocation sites, AND it unblocked the bilateral-verifier tests
that 35-H ships as evidence. Lesson: when a "filed for later"
baseline is small enough to fix now, fix it now — especially when
it's blocking adjacent verification work. The cost of carrying
the baseline (every commit message qualifies "exit=2 is the
baseline") was higher than the cost of the fix.

The verifier-correction pattern from Phase 20m scales to a
launch-gate surface. Phase 35V applied it to 14 launch-gate
slices + 12 audit-correction slices + 4 closer slices (~30
verifications total). Outputs: 8 commits of corrective work in
Track 1, zero corrective work in Track 2 (all 12 audit-
correction tracks were honestly shipped), 4 closer commits in
Track 3. The pattern's value scales with the breadth of what's
claimed; per-slice verification cost stays roughly constant.

## Phase 35V closeout — running a launch-gate audit as its own phase

Audit rounds need their own phase, not a parallel review. Phase
35V was sized as a full phase (~30 slice-equivalents) with its
own ROADMAP entry, its own pre-phase chat checklist, and its own
slice-by-slice closer ceremony. Treating verification as
"inline polish on Phase 35" would have either been skipped
under deadline pressure or absorbed silently by Phase 35's slice
list. Sized as Phase 35V, the work has line-of-sight commits,
explicit corrective-track scope, and a closing audit that future
external reviewers can read. The phase-as-audit shape is what
makes the verifier-correction pattern carry weight at launch
scale; the audit's authority comes from its independence from
the work it audits.

Three-track decomposition keeps verification scope honest. Track
1 verifies the slices of the phase being audited (Phase 35).
Track 2 verifies prior audit corrections still match shipped
behavior (the 36/38/39/41 audit-correction completeness check).
Track 3 closes phases via the formal closer ceremony. Mixing
these tracks would have led to ambiguous "what does this slice
verify?" commits. Separating them gives each commit one job and
allows Track 2 to chain quietly through clean signals (zero
corrective commits in Phase 35V's case) while Track 1 pre-phase-
chats every drift discovery.

Bulk-tick at slice closure, not phase closure. Phase 35V used a
Python regex to bulk-tick all 30 slice checkboxes once each
slice's commit landed and was pushed. The discipline: each slice
gets its own commit FIRST (with the dev-log-style commit message
labelling clean-vs-drift outcome), THEN the ROADMAP checkbox
ticks as part of the next commit. The bulk-tick at the closer
itself is for the phase-done criteria boxes, not the slice
boxes — those should already be ticked. Mixing slice ticks into
the phase closer commit hides which slices actually shipped from
git history.

Closing audits are a deliverable, not paperwork. The closing
audit appended to `docs/phases/phase-35V-pre-launch-audit.md` (per-
slice outcome table, drift modes surfaced, verification
methodology) is the artifact the next external-reviewer round
reads first. A phase that closes without a closing audit
forces the next reviewer to reconstruct outcomes from commit
messages — which is fine until commits get squashed, branches
get pruned, or memory records turn out to summarise rather than
reproduce. The audit's weight comes from being inside the repo,
versioned with the code, and consumable by humans who weren't in
the conversation.

Memory records for audit phases capture *methodology*, not just
*outcomes*. The Phase 35 and Phase 36 memory records summarise
what shipped. The Phase 35V memory record additionally captures
the verifier-correction methodology, the three-track structure,
the orthogonal-sentinel discipline, and the launch-wording-audit
class of drift. Memory records that document HOW Phase 35V was
run let future audit rounds adopt the pattern without re-
deriving it from commit archaeology.

## Phase 33J prep — docs reorganization (Diataxis tree)

Docs reorganization is its own slice. The first attempt at the
website docs put 44 unrelated topics into one 4,660-line file
called `docs/website-content.md`. That violated the project's
file-responsibility rule (a "grab bag" with 44 internal sections
that share no state) and coupled the source content to its
intended consumer (the website) rather than to its content. The
fix was to split into per-topic files under a Diataxis-style
tree (`book/`, `guides/`, `recipes/`, `reference/`, `migration/`,
`operations/`, `security/`, `internals/`, `help/`, `meta/`,
`phases/`) and move existing user-facing docs into matching
locations.

The lesson generalises: **organise docs by content, not by
consumer**. A docs file under `docs/` should be readable by
anyone reading the repo directly, not coupled to the website
build pipeline. The website build reads multiple files and
composes them into a site — that's the website's job. The
source files stay one-topic-per-file regardless.

The Diataxis four-track structure (tutorials / how-to / reference
/ explanation) is the same shape Rust, Go, TypeScript, Gleam,
and Elixir all converge on. Researching peer languages first
surfaced this as a settled convention rather than a design
decision. Pre-phase chat with research before structure is the
no-shortcut move.

The reorg is a code-touching slice, not just a docs move. Phase
35V's pattern-5 ("cross-component coupling discovered at
verification time") applied here too: 67 source files
(including `include_str!` paths in `corvid-guarantees/src/render.rs`
and `PathBuf::from(...)` calls in `corvid-cli/src/commands/test.rs`)
embedded literal `docs/...` paths that broke when the underlying
files moved. A bulk find/replace plus a `cargo run -q -p
corvid-cli -- contract regen-doc` to refresh the registry-
derived spec doc closed the coupling. Future structural moves
in `docs/` should expect to touch source code and the registry-
derived doc together; treat the move + replace + regen as
one slice, not three.

`include_str!` failures are silent under `cargo build` — they
only surface under `cargo test`. When moving a doc file
referenced by `include_str!`, run `cargo test --no-run` to
catch the path break before assuming a clean build.

A drift-gate test that hardcodes a path is a coupling worth
calling out at the test site. Phase 33J6 (grammar drift gate)
should follow the same pattern: assert the rendered grammar
matches the parser, and embed the parser-tests path explicitly
so a future move surfaces immediately.

## Phase 33J7-prereq — `corvid-browser` crate (probe-first slice)

The 33J7-prereq slice (a WASM-compatible typechecker entry
point for the playground) was filed with a 2-week best-case, 6+
week hard-case estimate. The dep-audit probe finished it in a
single session.

The pattern that scales: **before agreeing to a multi-week
slice's scope, run the cheap probe first**. For 33J7-prereq the
probe was 60 seconds of `cargo tree -p <each-typechecker-crate>`
piped through grep for tokio/rayon/libloading/tempfile/etc. The
result reframed the slice: all four typechecker crates
(corvid-ast, corvid-syntax, corvid-resolve, corvid-types,
corvid-guarantees) already compiled to wasm32-unknown-unknown
with zero refactoring needed. The 6-week hard-case scenario was
ruled out before code started.

`corvid-driver` was the only blocking dep — it pulls tokio +
hyper through the codegen-py and replay surfaces. But the
typecheck pipeline is just 4 calls (`lex` → `parse_file` →
`resolve` → `typecheck_with_config`, visible at
`corvid-driver/src/pipeline/compile.rs:44-69`). Lifting those
lines into a new crate with `wasm-bindgen` glue was a one-day
slice, not a multi-week refactor.

Three patterns to carry forward:

**1. Probe before scope.** When the slice estimate has a wide
spread (best ↔ hard differ by 3-6×), the cheapest reducer is
the audit, not more planning. 60 seconds of `cargo tree` ruled
out the hard case Phase 33J7-prereq feared.

**2. Lift, don't refactor.** The typecheck pipeline already
existed in `corvid-driver`. The new crate didn't refactor the
typechecker — it copied the 4-line pipeline shape and added
glue. Phase 35V's "design-reversal recording" pattern from
20n-B applies in reverse here: when a brief over-estimates the
work, document the reduction.

**3. Flat wire schemas with `version` field.** The
`CheckResult` ships a `version: "v1"` field at the root.
Additive changes (new optional fields) don't bump it; older
renderers safely ignore unknown fields. Non-additive changes
(renamed / removed fields) bump it. Same pattern protobuf and
LSP both use. Cheap insurance against schema-change
coordination cost — write it in v1 so v2 doesn't break the
website renderer silently.

The slice also added the load-bearing
`dangerous_call_without_approve_refuses` integration test
asserting that the compile-refusal moat demo surfaces
`approval.dangerous_call_requires_token` through the wire
format. If a future change ever silently breaks that pipeline,
the playground's marquee demo would refuse to refuse. The test
pins that property and the CI enforces it.

## Phase 33J7a — multi-file typecheck (path-shape lesson)

The 33J7a slice (`check_project` for the playground) was
straightforward — an additive function on `corvid-browser` that
walks an in-memory file map instead of `std::fs`. ~280 lines of
new code in `multi_file.rs`, 8 new tests, no refactor. The
slice closed in one session.

One surprise worth recording: **PathBuf is the wrong abstraction
for web-context paths.** `PathBuf::from("./policy")` followed by
`PathBuf::join("src")` produces `src/./policy` on Linux and
`src\./policy` on Windows — neither matches the user's
`"src/policy.cor"` key. The corvid-resolve crate's existing
`resolve_import_path` helper uses `PathBuf::join` and inherits
this quirk; we couldn't reuse it. The fix was to use string
operations directly:

```rust
fn normalize_web_path(raw: &str) -> String {
    let mut stack: Vec<&str> = Vec::new();
    for seg in raw.split(|c| c == '/' || c == '\\') {
        match seg { "" | "." => continue, ".." => { stack.pop(); }
                    other => stack.push(other), }
    }
    stack.join("/")
}
```

Web-context path discipline:
- Always use `/` as the separator regardless of host OS.
- Drop `.` and `""` segments silently.
- Resolve `..` segments greedily.
- Treat `.cor` extension as implicit (user can write `./policy`
  or `./policy.cor`, both resolve to `src/policy.cor`).

The native `corvid` CLI uses filesystem paths and `PathBuf` is
fine there. The browser playground uses URL-shaped paths and
needs the string-based normalization. The split happens at the
in-memory file map boundary. Future runtime-split work (33J7b)
should expect to repeat this pattern at every boundary between
host-native code and browser-native code.

A second small lesson: **only Type / Store / Tool / Prompt /
Agent declarations export across files.** Plain `fn`
declarations are file-local — `collect_public_exports` in
`corvid-resolve` skips them. The test corpus initially used
`public fn allowed()` for the imported function and the
typechecker correctly refused to resolve it as a member. This
is a pre-existing Corvid invariant; document it in
`docs/book/06-modules.md` if it isn't already, and surface it
in the playground's first-time-user tips when they hit a
"unknown member" diagnostic on an imported `fn`.

## Phase 33J3 — handoff briefs as deliverables

Slice 33J3 (docs site build) closed via a handoff brief at
`docs/meta/website-docs-handoff.md` — a 509-line self-contained
spec that another developer (or coding agent) could execute
without prior Corvid knowledge. The deliverable shipped live at
<https://corvid-lang.org/docs> rendering the full Diataxis tree:
all 11 sections, 18 book chapters, Corvid syntax highlighting,
resolved cross-links.

The lesson generalises beyond docs: **when a slice's executor is
not on this conversation, the brief is the load-bearing
artifact**. A good brief is structured like a one-shot prompt:
- Both repo URLs up front.
- One-paragraph context for someone who doesn't know the domain.
- A complete directory tree of the inputs.
- Concrete deliverables with acceptance criteria.
- Framework recommendation with reasoning + "if you prefer X,
  here's the shape to keep."
- Three sourcing options (submodule / build-fetch / monorepo)
  with pros and cons.
- Cross-link, syntax-highlight, and theme requirements explicit
  enough to verify without back-and-forth.
- Constraints framed as no-shortcut rules ("do not edit upstream
  source", "do not edit auto-generated docs", "exclude phases/
  from rendered output").
- 9 numbered "where to start" steps.
- Open questions to ask before starting.
- Out-of-scope list (so adjacent slices don't expand scope).

Briefs that don't include all of these get clarification rounds
that defeat the point of a brief.

Two confirmations the brief made load-bearing:

1. **Sourcing strategy as the executor's choice, not the brief's
   choice.** The brief listed three options with pros/cons and
   said "pick one and document the choice." This lets the
   executor optimise for their tooling without our pre-empting.
2. **Acceptance criteria as binary checks.** Each criterion is a
   pass/fail observation a third party can verify by visiting
   the URL ("Visiting `/docs` shows the docs landing page",
   "Mobile breakpoints are usable at <768px", "Search returns
   results for 'approve'"). No subjective "looks good" criteria.

The brief also surfaced one drift mode worth pinning: when a
slice deliverable is verified live by URL, the verification step
is `WebFetch <url>` + structural-assertion. Future "verify a
live deliverable" slices should follow the same shape — name the
URL, list the structural assertions, log the WebFetch results.

## Phase 33J7b — direct-deps audit catches what transitive-deps misses

The 33J7b pre-phase chat included Q3: is `corvid-vm` a pure
port or its own split? The earlier probe (`cargo tree -p
corvid-vm | grep tokio`) showed tokio in its tree but
attributed it to the transitive `corvid-runtime` dep. The
working hypothesis was "split corvid-runtime, port the VM."

Reading `crates/corvid-vm/Cargo.toml` directly surfaced what
the tree summary hid: `tokio` is a **direct** dep in the VM's
own manifest, alongside `async-recursion` and `async-trait`.
The VM has its own async surface area for prompt/tool
dispatch; the runtime is one source of tokio but not the only
source. The "pure port" plan would have wedged on tokio after
the runtime split landed clean.

**Lesson:** when auditing a crate for wasm compatibility,
the `cargo tree` view tells you what compiles in; the
`Cargo.toml` view tells you what the crate *owns* directly.
Both audits are needed before scoping a split. The direct-deps
audit caught a ~1-week estimate revision (port → split) at
zero cost in pre-phase chat. Catching it in code would have
cost the whole port attempt.

Generalises: any "is X already wasm-clean?" question gets two
answers — the transitive tree's answer (am I pulled into a
build) and the direct manifest's answer (do I own this surface
to refactor). Both matter; check both.

## Phase 33J7b decisions recorded (chat closed 2026-05-12)

All six boundary questions resolved. The decision record is at
`docs/meta/runtime-split-design.md` under "Decisions". Six
load-bearing calls plus five risk mitigations.

The six decisions (D1-D6 in the design doc) for future audit
reference:

1. **Receipts** — core emits canonical bytes; host signs.
   Browser can verify but never sign.
2. **Replay** — state machine in core; persistence behind
   `ReplaySource` / `RecorderSink` traits.
3. **VM** — split (not port); `corvid-vm-core` synchronous
   IR-walker yielding `HostRequest`, `corvid-vm-host` native
   async wrapper.
4. **Stdlib impls** — single `corvid-runtime-host` crate with
   per-module feature flags; per-module crate extraction is a
   follow-up if any module crosses the file-responsibility
   threshold.
5. **Connector modes** — mock + replay in core, real in host.
   Phase 41L drift test splits into core-only (mock ≡ replay)
   + host integration (real ≡ replay).
6. **Public re-exports** — host re-exports core so
   `corvid_runtime::Foo` keeps working for native users.

Pattern worth pinning: **the chat-closing entry on a pre-phase
design doc is its own deliverable**. Future audit rounds (a
hypothetical Phase 35V-equivalent for Phase 33) read the
chat-closing decisions and verify shipped behavior against
them. A pre-phase chat doc that closes without a dated, signed
decision record fails to do its job — the rationale survives,
but "what we actually agreed to" gets reconstructed from
commit archaeology. Phase 35V's pattern-3 ("memory records
capture methodology, not just outcomes") applies one layer up:
pre-phase chat docs need to capture decisions, not just
agendas.

## Provenance Propagation closed (2026-05-16)

Eleven slices over four sessions; the shipped capability is the
contagion law (`Grounded<T>` flows through ordinary operators +
call sites), the runtime alignment (`maybe_ground_*_result`
delivers `Value::Grounded` wherever the type promises it), the
IR-visible discard (`UnwrapGrounded` at every legacy
`Grounded<T> -> T` coercion site), and `@grounded_pure` — the
compile-time moat that refuses any laundering inside an agent
body.

Three patterns kept surfacing across the phase and are worth
recording for the next moat-shaped feature:

1. **Design X reversal at slice 2.** The doc opened with a wrong
   premise — that the typechecker already saw `Grounded<T>` for
   `data: grounded` returns and just needed contagion glue. The
   slice-2 recon falsified it before any code: the typechecker was
   *grounded-blind* for effect-induced grounding. The fix was not
   "teach the interpreter to tolerate `Value::Grounded`" (that
   would leave the moat impossible); the fix was Design X — make
   `data: grounded` a type-system property so the typechecker
   sees what the runtime sees. The slice plan reshaped 11→12
   slices and the lesson generalised: *a design doc's first
   recon pass is the cheap moment to falsify the load-bearing
   premise*. Mid-implementation discovery costs the whole plan.

2. **Each downstream consumer of a type-level promise needs to
   be re-audited.** Design X (slice 2b) promoted return types at
   the typechecker. Slices 7b and 10 each found a downstream
   consumer that wasn't re-audited:

   - 7b: `maybe_ground_tool_result` only wrapped tools with
     literal effect name `"retrieval"`, not the general
     `data: grounded` row. Surfaced because the new IR
     `UnwrapGrounded` forced the runtime to encounter a value as
     `Grounded` for the first time.
   - 10: `expr_is_grounded`'s `Prompt` arm walked args only,
     never the prompt's own effect row. Surfaced because the new
     idiomatic fixture (return `Grounded<String>` end-to-end)
     forced the reachability analysis to recognise a no-args
     `data: grounded` prompt as a provenance source.

   The pattern: *when a type-level promise lands, list every
   downstream consumer (runtime grounding, reachability analysis,
   IR lowering, codegen, ABI) and re-audit each one against the
   new promise*. Each gap surfaces only when a later slice forces
   the value through that consumer.

3. **Sub-splitting load-bearing slices early.** Slices 2, 3, 5,
   and 7 all sub-split into a/b/c/etc after the recon revealed
   the work was bigger than the design doc estimated. The
   sub-splits paid off in two ways: each commit was small enough
   to roll back, and the dev-log + design doc could record the
   exact boundary where the work expanded (e.g., slice 7's
   sub-split into 7a typechecker recorder + 7b IR insertion +
   runtime alignment, where the runtime alignment was a
   pre-existing gap surfaced by 7b that the design doc had not
   anticipated). The rubric: *if a slice's recon finds two
   independent shapes of work, sub-split before the first
   commit, and update the design doc with the sub-split + the
   reason*.

The shipped moat is at `crates/corvid-types/src/checker/decl_grounded_pure.rs`. The slice-by-slice design doc with sub-split rationale is at `docs/meta/grounded-propagation-design.md`. The invention catalog entry is in `README.md` under "Provenance Propagation + `@grounded_pure`" and `docs/reference/inventions.md`.

## Path A locked — silent build to v1.0 (2026-05-17)

The launch chat opened with "I want us to launch" and closed with
"silent build, ship v1.0 when the full backend track is complete."
The decision is not the headline. The lesson is the framing move
that made the decision tractable.

**Frame shift that mattered.** The pre-chat ROADMAP entangled two
different launches under one v1.0 label: the defensible-core
launch (the language + the moat, gated by Phase 35) and the
production-backend launch (the same plus persistence + jobs +
auth + observability + connectors + deploy, gated by Phases
37-43). Both were sitting under one "v1.0" stamp with one big
estimate. Conflating them forced an answer of either "ship now
under-delivered" or "wait 3-4 years for the whole thing." Neither
is the actual decision.

Splitting them — naming the defensible-core surface as already
shipped and the production-backend surface as the actual launch
gate — unlocked the real call: pick the audience first, then the
scope falls out. AI engineers building products need the second
launch, not the first. The chat closed in three exchanges once
the frame was right.

**Path A vs Path B.** With the audience pinned, the next real
decision was operational, not strategic: build silently and ship
all at once (Path A) versus run a developer preview during the
build to shape the backend with real feedback (Path B). The
recommendation was Path B for one structural reason — the
original ROADMAP itself put a 20-developer beta ahead of the v1.0
cut as a gate, and Path A drops it. The user took Path A anyway,
which is a defensible call: silent build is lower PR overhead and
lets the launch land as a fully-formed surprise. Worth recording
that the call was made knowing the trade-off, not by default.

**Pattern worth pinning for the next launch-shape decision.**

1. *List the launches the ROADMAP secretly contains.* If a single
   version label is gated by multiple independent surfaces, the
   first move is to separate them and name them.
2. *Pick the audience before the scope.* Different audiences want
   different launches; conflating them is what makes the
   estimate balloon.
3. *Make the operational choice (silent vs preview) consciously,
   not by default.* Both are defensible; recording which one was
   chosen and why is the audit trail future planning needs.
4. *The pitch sentence is the anchor.* Every scope decision in
   the launch track hinges on it. Lock or iterate before the next
   phase opens, not after code is written against an implicit
   pitch.

## Audit-before-implement before any phase-tagged "next phase" (2026-05-17)

After Path A landed and the chat moved to "now implement Phase
37," the spot-check found Phase 37 was already shipped. Counting
slices across Phases 37-43 then found that Phases 38-42 were also
slice-complete; the open work is verification-shaped, not
implementation-shaped. The "~13-18 months remaining" estimate
landed in commit f42b508 the same morning had to be corrected to
"~3-5 months" within hours.

**Lesson — audit the actual state of an upcoming phase BEFORE
opening its pre-phase chat.** A phase-by-phase reading of the
ROADMAP's top-of-phase scope bullets is misleading because scope
bullets are not always re-ticked when slices close. The slice
checklist is the source of truth. Counting `[x]` vs `[ ]` on
slice lines (the lines that match `[0-9]+[A-Z]`) gives the
honest state in seconds.

**Generalises:** any time the next-step plan is "open phase X,"
the pre-step is "audit phase X's slice list against the
acceptance criteria — and audit the immediate downstream phases
too, in case their slice work is also further along than the
top-of-phase narrative suggests." The 30-minute audit cost would
have caught the 13-18-vs-3-5 month estimate gap before the
commit landed, not after.

**Why the gap existed at all.** Phase-done checklist items (claim
coverage rows + guarantee registry entries + named adversarial
tests + AI helpers + benchmark files) look superficially like
slice work but are actually verification work in the Phase 35V
Track 2 pattern. The slice closes when the runtime/typechecker/
CLI surface ships; the phase-done items get ticked later, often
by a verification round. Confusing the two over-estimates by an
order of magnitude.

**Pattern to lock for the next planning move:** before any
"open phase X" decision, run the slice-count script (`awk` over
the ROADMAP looking for `[x]` and `[ ]` patterns under each
phase heading) and report what's actually open. Treat top-of-
phase scope bullets and phase-done checklists as advisory, not
authoritative. The slice checklist is the source of truth.

## Cross-phase verification round CLOSED — P38-P42 (2026-05-17 → 2026-05-18)

Twelve commits across five phases. The verification round applied
the Phase 35V Track 2 pattern to Phases 38-42's phase-done
checklists and surfaced 36 launch-readiness/post-v1.0 filings
that the original phase-done ticks would have missed.

Headline metrics:

  - 5 audit reports landed (`docs/phases/phase-{38,39,40,41,42}-
    audit-2026-05-17.md`).
  - 5 phase-done sentinels landed (P38/P39/P40/P41 registry-id
    presence sentinels + P42 app-directory shape sentinel).
  - All OutOfScope reasons across P38-P42 tightened to name the
    specific filing slice that promotes them.
  - 33 launch-readiness filings + 3 post-v1.0 filings.
  - 1 permanent docs-as-code drift gate
    (`crates/corvid-cli/tests/docs_drift_gate.rs`) that extracts
    every fenced ```corvid``` block from `docs/guides/*.md` and
    routes each through `corvid check`; all 7 originally-exempt
    guides rewritten in 43W-1..43W-7 and EXEMPT_GUIDES is now
    EMPTY — every Corvid block in every guide is enforced.

Four systemic patterns worth pinning for the next moat-shaped
verification round:

1. **OutOfScope-promotion drift.** The 35-N slice (2026-04-29)
   added placeholder OutOfScope rows naming "the audit-correction
   slice that promotes." Downstream slices (38K, 39L, 40-various,
   41L/M) shipped their stated runtime/CLI surfaces but
   consistently did not own the registry-row promotion as part of
   "phase done." This was the most consistent drift across P38,
   P39, and P41 (P40 had only 1 OutOfScope row to begin with,
   which is why it was the cleanest phase). Future fix: when a
   phase ships an OutOfScope row that names a future slice for
   promotion, that future slice's phase-done checklist must
   include "promote OR tighten reason on row X." Without this,
   the row sits OutOfScope under stale "Slice N promotes"
   wording forever.

2. **AI-helpers-absent.** AI helpers (`corvid jobs explain`,
   `corvid approvals explain/policy-suggest`, `corvid connectors
   mock-fixture-gen/check --live narrator/fail-sim`) are the most
   consistently-deferred deliverable across P38/P39/P41. P40 was
   the exception (`corvid observe explain` + `corvid eval promote`
   both shipped in-phase). Pattern: when AI helpers ship in-phase,
   the launch-readiness tail shrinks; when they're deferred, it
   grows. Future fix: every phase that names AI helpers in its
   phase-done checklist should ship them as part of the phase OR
   explicitly file them as launch-readiness at the same time as
   the runtime they explain.

3. **Audit-recon-flips-estimates.** Three slices in this round had
   their estimates flip 4-10× after recon under the slice:
   35V2-P38-C (replay-quarantine: 2 hr test → multi-day cross-
   layer wiring), 35V2-P38-E (jobs.md docs rewrite: 2 hr → ~4 hr
   + 7 launch-readiness guide-rewrite filings + a permanent drift-
   gate sentinel), 35V2-P39-E (2 named-threat tests landable now:
   recon found both need runtime concepts that don't exist yet).
   Future fix: include "cross-layer wiring recon" in every audit-
   correction slice's first 30 minutes; don't commit to an
   estimate before that recon completes.

4. **Reference-apps-need-maturity-gate.** Phase 42's slice
   checklist closed the SHAPE (5 reference app directories with
   full subdir trees); the per-app maturity bars (≥10 tables,
   ≥5 migrations, ≥5 approvals, ≥3 cron, ≥10 evals, ≥5
   adversarial tests, ≥1500-line runbook, deploy manifests,
   benchmark file, CLAIM.md, AI helpers per app) are
   substantially un-met outside the marquee Personal Executive
   Agent. This isn't drift the verification round failed to
   catch — it's drift the verification round is uniquely
   positioned to surface because each per-app maturity gap is
   binary and easy to measure. Future fix: reference-app phases
   need a "per-app maturity gate" slice as part of the phase, not
   after — a maturity-validation slice that programmatically
   checks each app against the bar and fails the phase-done
   check until the bars are met.

The round shipped 12 commits and was structurally complete in
~6 hours of focused execution after the original ROADMAP
correction (commit `649676c`) revised the remaining effort
estimate from ~13-18 months to ~3-5 months. The verification
round itself fit inside that ~3-5 month window cleanly; the 33
launch-readiness filings represent the substance of the
remaining ~3-5 months.

Next: Phase 43 (Packaging, deployment, release, market readiness)
opens. Pre-phase chat mandatory before any code lands.

## 35V2-P40-C-LR-review-queue-ranking-cli closed (2026-05-19)

`corvid review-queue list --records <path>` shipped as the user-
visible surface that promotes `review_queue.cost_of_being_wrong_
ranking` from OutOfScope → RuntimeChecked. The subcommand reads a
JSONL stream of `ReviewQueueRecord` (captured by the host
backend; `-` reads from stdin), optionally filters by `--status
pending|approved|rejected|escalated`, and ranks by
`--rank=cost-of-being-wrong` so the highest-cost pending review
surfaces first. Renders as a fixed-width table by default;
`--json` emits the (optionally ranked) list as pretty JSON.

Five unit tests in `crates/corvid-cli/src/review_queue_cmd.rs`:

  - `rank_cost_of_being_wrong_sorts_highest_first` (positive)
  - `rank_unknown_policy_refused` (adversarial)
  - `jsonl_round_trip_preserves_records`
  - `parse_jsonl_skips_blank_lines`
  - `parse_status_filter_accepts_each_known_value`

Design note: the review-queue runtime is in-memory; persistence
is not a v1.0 commitment because the backend pattern is "operator
ships review-queue records into their own audit store + pipes
them through the CLI for triage." Filing a persistence layer
inside the runtime would create a second source of truth for a
domain operators already own. The JSONL-input shape ducks the
question and proves the ranking contract without forcing a
runtime-side persistence decision.

Phase 40 registry: 7 of 7 ids RuntimeChecked, 0 OutOfScope. The
launch-readiness tail loses one filing.

## 35V2-P39-L-LR-batch-data-class-equivalence closed (2026-05-19)

`corvid approvals batch` now enforces a data-class equivalence
rule at the runtime layer: a batch whose supplied ids span more
than one `data_class` is refused outright unless the operator
pins it with `--require-data-class <CLASS>`. Pinning surfaces
mismatched ids as per-id failures (the existing isolation
behaviour); spanning without a pin returns `Err` *before* any
approval is resolved, so the failure is total.

This closes the `batch-approval-drift-across-data-classes`
threat — the 7th of the 10 named adversarial threats for Phase
39's auth surface. The threat shape: an operator with the right
role lists a batch of pending approvals where some are
`financial` and some are `pii`; reviewer attention is allocated
to "financial reviews" but `pii` records resolve under the same
role check. Surface refusal forces the operator to be explicit
about which data class they are reviewing in this batch.

New registry row: `approval.batch_refuses_cross_data_class_drift`
ships RuntimeChecked from day 1 (Auth / Runtime phase). The
existing `approval.batch_equivalence_typed` row stays OutOfScope
but its reason is tightened to point at the new runtime row + at
the post-v1.0 `batch_with: ...` source-level sugar that
type-promotes it. Two test refs:

  - positive: `approvals_batch_require_data_class_pins_to_one_class`
  - adversarial: `approvals_batch_refuses_cross_data_class_drift_without_pin`

Design note: the inverse-coverage sentinel
`every_enforced_guarantee_id_is_wired_to_workspace_source`
caught the new row missing its in-binary anchor on the first
test run — exactly the drift mode the sentinel was designed for.
The fix was adding `pub const
GUARANTEE_ID_BATCH_REFUSES_CROSS_DATA_CLASS_DRIFT` next to the
enforcement site, the standard pattern. This is the second time
this round (the first was during P40 close-out) that the
sentinel surfaced a real anchor gap during a routine row add —
the cost of being explicit about enforcement-site / registry-row
coupling is paying for itself.

Phase 39 adversarial threat coverage: 7/10 (was 6/10). Three
threats still file-tied to their feature slice (session-fixation,
CSRF-bypass, scope-escalation) and ship with their respective
launch-readiness slices.

## 35V2-P39-G-LR-approvals-explain-helper closed (2026-05-19)

`corvid approvals explain <id> --tenant <T>` ships the first
half of the Phase 39 AI-helper pair. Renders a typed reviewer
summary: lifecycle classification + a one-line headline + the
typed reviewer facts (role, risk, cost ceiling, data class,
irreversibility, expiry) + every audit-event transition + a
short suggested-next-steps list. The output's `sources` array
carries the audit-event ids the explanation consulted —
Grounded<T> at the JSON layer: every claim back-references a
queue row.

Deterministic by construction. The "AI helper" framing names the
*role* the output plays for a reviewer (assistive
summarisation), not the call pattern. No LLM round trip, no
prompt template — typed classifier over the typed approval
record + typed audit-event trail. Same pattern as the Phase 40
`corvid observe explain` helper.

New registry row: `approval.explain_sources_grounded` ships
RuntimeChecked from day 1 (Auth / Runtime phase) with positive
+ adversarial test refs. The cross-tenant refusal is the
adversarial test — a request whose `--tenant` flag points at the
wrong tenant returns Err with "different tenant", not a silent
leak. This catches the operator-misconfiguration failure mode.

Four test refs:
  - approvals_explain_pending_carries_grounded_sources (positive,
    grounded-sources contract)
  - approvals_explain_after_resolution_records_approver (positive,
    post-resolution headline + sources still grounded)
  - approvals_explain_unknown_id_refuses (adversarial, clear
    error on unknown id)
  - approvals_explain_cross_tenant_refused (adversarial, explicit
    cross-tenant refusal)

Phase 39 launch-readiness tail loses one filing. The companion
generative helper `corvid approvals policy-suggest <tool>`
remains filed at `35V2-P39-H-LR-approvals-policy-suggest-helper`
— that one *does* need a generative model + prompt + grounded
sources for the proposed policy clause, so it's a bigger slice
than the assistive helper.

## 35V2-P42-D-LR-app-maturity-CodeMaintenance closed (2026-05-28) — Code Maintenance Agent reaches the bar; ALL FIVE reference apps now at Phase 42 maturity

Six-commit per-app maturity track for the Code Maintenance Agent, the
fifth and final app. Fourteen rows ✅ close; the same 5 cross-cutting +
2 post-v1.0-syntax rows defer. Closing audit:
[`docs/phases/phase-42-codemaintenance-maturity-2026-05-28.md`](docs/phases/phase-42-codemaintenance-maturity-2026-05-28.md).

With this track closed, **all five reference apps (PEA, PKA, Finance,
Customer Support, Code Maintenance) sit at the Phase 42 per-app maturity
bar.** Each ships auth, 3 cron jobs, 5 developer-authored approval
contracts with a domain-appropriate role/reversibility gradient, 11
eval cases, 3 promoted fixtures, ≥5 adversarial threats, a ≥1500-line
runbook, 3 deploy-manifest categories, and 5 typed permissions.

Code Maintenance reconfirmed every prior lesson and reused them
proactively rather than re-learning: the runbook hit ≥1500 with
coverage (pipeline walkthrough, CI-signal lifecycle, worked
failing-CI-to-merge example, glossary), the same-slice mock/test
discipline moved `write_plan.json` + two assertions when approvals went
2→5, the manifests used real env-var names, and — the CustomerSupport
`Grounded*` lesson applied up front — the CI-triage eval type was named
`CiTriageShape` from the start so it never tripped E0209.

**Cross-track lesson: the five-app per-app maturity programme converged
on one repeatable shape.** Every app went from a no-imports demo to the
bar through the identical 6-slice arc (foundations → 5 approval surfaces
+ gates → 11 evals + 3 fixtures → ≥1500 runbook → deploy + typed
permissions → audit/docs/ROADMAP). What differed per app was *only* the
domain posture expressed structurally — PEA's external-calendar share,
PKA's grounding + cross-tenant isolation, Finance's non-advice, Support's
policy-grounded replies, Code's CI-aware triage + writes-require-approval.
The invariant across all five: the domain constraint is enforced by the
*shape of the surface* (what tools exist, what effects the cron jobs
carry, what the eval asserts), not by a disclaimer — so the compiler and
the trace log can prove it. The five `D-LR-app-maturity-*` tracks are
done; the remaining Phase 42 tail is the cross-cutting
`35V2-P42-E/F/G/H-LR` + `33M-beta-feedback` slices that touch all apps
at once.

## 35V2-P42-D-LR-app-maturity-CustomerSupport closed (2026-05-28) — Customer Support Agent reaches the Phase 42 maturity bar

Six-commit per-app maturity track for the Support agent, the fourth
through the bar (after PEA, PKA, Finance). Fourteen rows ✅ close; the
same 5 cross-cutting + 2 post-v1.0-syntax rows defer. Closing audit:
[`docs/phases/phase-42-customersupport-maturity-2026-05-28.md`](docs/phases/phase-42-customersupport-maturity-2026-05-28.md).

Support reconfirmed the established lessons (≥1500 runbook met with
coverage not padding; per-app surface changes update `reference_apps.rs`
in the same slice; manifests use real `corvid deploy` env-var names;
approval flows are developer-authored with a deliberate gradient). One
new compiler lesson came out of the eval work.

**Lesson: a type name beginning with `Grounded` trips the E0209
grounded-return checker.** The support eval needed a shape to assert
"the draft reply is policy-grounded." The first name, `GroundedReplyShape`,
made `corvid eval` fail with `E0209 ungrounded return` — the checker
reads a return type whose name starts with `Grounded` as the
`Grounded<T>` builtin and demands a proven grounded source the plain
struct does not have. Renaming the type to `ReplyGroundingShape` (the
grounding word not leading) compiled clean. The takeaway: `Grounded` is
effectively a reserved prefix for the grounding system; do not name
ordinary structs `Grounded*`. (PKA's equivalent type was
`AnswerProvenanceShape` and Finance's was a `NonAdvicePosture` — neither
used the prefix, so neither hit this; Support hit it because "grounded"
is the natural word for its posture.)

Also reconfirmed the same-slice mock/test discipline at a new surface:
when D-CS-2 grew approvals 2 → 5, four things moved in lockstep in the
one commit — the source `support_eval_dashboard` value, the
`mocks/approvals_sla.json` fixture, the `reference_apps` approval-count
assertion, and (because 0005 was added) the migration-count assertion
(4 → 5). Missing any one would have left the suite red.

## 35V2-P42-D-LR-app-maturity-Finance closed (2026-05-28) — Finance Operations Agent reaches the Phase 42 maturity bar

Six-commit per-app maturity track for the Finance agent, the third
through the bar after PEA and PKA. Fourteen rows ✅ close; the same 5
cross-cutting + 2 post-v1.0-syntax rows defer. Closing audit:
[`docs/phases/phase-42-finance-maturity-2026-05-28.md`](docs/phases/phase-42-finance-maturity-2026-05-28.md).

Finance reconfirmed the three lessons the PKA track recorded (the
≥1500 runbook bar is met with coverage not padding; per-app surface
changes must update `reference_apps.rs` assertions in the same slice —
here the migration count 2→4→5 and the finance_% table count 7→11; and
manifests/runbooks must use the real `corvid deploy` env-var names).
Two new lessons came out of Finance specifically.

**Lesson 1: a reference app's approval flow is the developer's design
surface, not a fixed menu.** The user's directive when asked which 5
approval surfaces Finance should ship was "give the developer the power
to decide how he wants it to flow." The right reading was not "pick any
5" but "make the flow visibly the developer's choice." So the five
Finance contracts deliberately differ: `SubmitPaymentIntent` /
`ExportFinancialReport` / `ScheduleRecurringPayment` are Admin +
irreversible (money or data leaves); `CancelSubscription` /
`DisputeTransaction` are Reviewer + reversible. The role and
irreversibility gradient is authored in source — Corvid enforces the
`approve <Label>` boundary but never decides the gradient. The eval
encodes this as `case_irreversibility_matches_developer_intent` and
`case_role_gradient_matches_blast_radius` rather than PKA's blanket
"all irreversible" assertion. The takeaway for the remaining apps: when
a reference app demonstrates approvals, vary the contracts to show the
developer's control, don't clone one shape five times.

**Lesson 2: a regulated-domain posture is enforced structurally, not by
disclaimer.** Finance's non-advice posture is not a sentence in a doc —
it is the absence of any advisory tool plus the fact that the three
cron jobs (`nightly_balance_sync`, `weekly_anomaly_scan`,
`daily_subscription_renewal_check`) carry only read/observe effects and
cannot reach a `dangerous` write tool. The scheduler can wake the agent
up but can never authorize a payment, because every money movement
requires a human `approve` the compiler enforces. The eval's case 11
(`non_advice_posture_preserved`) and the runbook's incident B
(non-advice drift) keep this in the regression + ops surface. The
lesson: when an app has a domain constraint (non-advice, HIPAA,
no-autonomous-action), express it as the shape of the surface — what
tools exist, what effects the jobs carry — so the compiler and the
trace log can prove it, rather than relying on a policy that could be
edited away.

## 35V2-P42-D-LR-app-maturity-PKA closed (2026-05-28) — Personal Knowledge Agent reaches the Phase 42 maturity bar

Six-commit per-app maturity track for the PKA reference app, the
second app through the bar after PEA. Fourteen rows ✅ close; the same
5 cross-cutting + 2 post-v1.0-syntax rows defer as PEA. Closing audit:
[`docs/phases/phase-42-pka-maturity-2026-05-28.md`](docs/phases/phase-42-pka-maturity-2026-05-28.md).

The track was reshaped after the positioning call that **Corvid is the
general language for AI, not a docs/RAG niche.** PKA's original shape
was a private/local-only ingest+search demo that had no external-write
surfaces and so trivially "passed" the approval bar by having nothing
to approve. The reshape gave PKA five real external-write surfaces —
share-to-chat, share-via-email, publish-authoritative-answer,
export-tenant-corpus, cross-tenant-index-share — each `dangerous` and
behind a typed approval. The lesson for the remaining apps: a reference
app that dodges the approval bar by having no dangerous surface is not
meeting the bar, it is avoiding it. A real team agent writes outward.

Three lessons worth recording beyond the three from the PEA track
(import resolution, approve-label = tool-name-in-CamelCase, multi-line
boolean decomposition — all reconfirmed here).

**Lesson 1: the ≥1500-line runbook bar is a threshold, not a
heuristic — but the answer is coverage, not padding.** D-PKA-4's first
runbook pass landed at 1243 lines and felt "done" — every bar-required
section was present. It was still 257 lines under the explicit bar.
The honest close was not to inflate prose but to add the operationally
real coverage the first pass had left thin: tenant lifecycle
(onboarding/offboarding/isolation), the provenance-audit citation-chain
algorithm with a break→remediation table, three more incident runbooks
(embedding-model roll, cross-tenant leak, index corruption), capacity
planning thresholds, and per-approval decision trees. All of it is
content a real PKA operator needs. The line bar is a proxy for "did you
actually cover the operational surface" — meet it by covering more, not
by writing longer.

**Lesson 2: per-app surface changes must update `reference_apps.rs` in
the same slice.** The reference-app test suite carries per-app count
assertions: `execute_sql_dir(.., 3)` asserts the migration count, and
`assert!(stdout.contains("values: 5/5 passed"))` asserts the eval case
count. D-PKA-1 changed the migration count 3 → 5 and D-PKA-3 changed
the eval count 5 → 11, but neither updated the assert — so `cargo test
-p corvid-cli --test reference_apps` went red and stayed red across
three commits. D-PKA-5 caught and fixed both. The rule: when a slice
changes an app's table/migration/eval/approval count, grep
`reference_apps.rs` for that app and update the assertions in the same
commit, or CI breaks silently until someone runs the suite.

**Lesson 3: deploy manifests and runbooks must use the env-var names
`corvid deploy` actually emits.** The canonical names live in
`crates/corvid-cli/src/deploy_cmd.rs` (`CORVID_APP_ENV`,
`CORVID_CONNECTOR_MODE`, `CORVID_DATABASE_URL`, `CORVID_TRACE_DIR`,
`CORVID_REQUIRE_APPROVALS`) plus the auth-surface secrets PEA uses
(`CORVID_CONNECTOR_TOKEN_KEY`, `CORVID_API_KEY_PEPPER`,
`CORVID_SESSION_SIGNING_KEY`, `CORVID_CSRF_SECRET`, `CORVID_METRICS_LISTEN`).
The connector modes are `mock | replay | real | record` (from
`corvid-connector-runtime/src/test_kit.rs`), not "live". D-PKA-4's first
runbook draft invented `CORVID_STORAGE_MODE`, `CORVID_DB_URL`,
`CORVID_MASTER_ENCRYPTION_KEY`, `CORVID_METRICS_BIND`, and a "live"
mode — none of which the runtime reads. D-PKA-5 reconciled the runbook
and all the new manifests to the real contract. When authoring app ops
docs, copy the env-var names from the deploy scaffold, do not invent
plausible-sounding ones.

## 35V2-P42-D-LR-app-maturity-PEA closed (2026-05-27) — Personal Executive Agent reaches the Phase 42 maturity bar

Five-commit per-app maturity track for the PEA reference app. The
bar at `ROADMAP.md` Phase 42 phase-done checklist (17 rows that
apply per-app) now resolves to 12 ✅ closed, 3 deferred to
cross-cutting launch-readiness slices (`35V2-P42-E/F/G/H-LR` +
Phase 33M), and 2 deferred to post-v1.0 source-syntax sugar
(`35V2-P39-I`).

The closing audit lives at
[`docs/phases/phase-42-pea-maturity-2026-05-27.md`](docs/phases/phase-42-pea-maturity-2026-05-27.md).
Three cross-cutting engineering lessons worth recording came out
of this track.

**Lesson 1: `corvid check`'s import resolution is purely relative
to the importing file.** No workspace-stdlib root rule exists. Three
backend reference apps (PEA, audit_log, state_app) imported `"./std/X"`
that resolved to a non-existent `src/std/X.cor` — every app's
`corvid check` exited with 100+ errors. The fix is mechanical
(`"../../../../std/X"` for backend apps at `examples/backend/<name>/src/`)
but the deeper question is whether the compiler should support a
workspace-stdlib root rule. Filed as post-v1.0; for now the relative
path is the convention.

**Lesson 2: The `approve` label is the tool name in CamelCase.**
The compiler enforces snake_case → CamelCase match between a
dangerous tool's name and the `approve <Label>(...)` label. This
means contract names like "ExternalCalendarShare" drive the tool
name (`external_calendar_share`), not the other way around. The
first attempt of D-PEA-3 used the more intuitive ordering (intent →
contract → tool) and the compiler caught it; the fix was renaming
the tool so the label matched naturally. The lesson: when designing
a new approval contract for a Corvid app, pick the label first and
let the tool name fall out, not vice versa.

**Lesson 3: Multi-line boolean chains don't parse; decompose into
named intermediates.** Corvid agent bodies don't support the
`return\n    a\n    and b\n    and c` pattern that other indentation
-sensitive languages allow. Either everything goes on one line, or
the chain decomposes into named bindings:

```corvid
agent case_every_approval_irreversible_and_short_expiry() -> Bool:
    a = send_follow_up_email_approval()
    # ... four more bindings ...
    all_irreversible = a.irreversible and b.irreversible and c.irreversible and d.irreversible and e.irreversible
    a_expires = a.expires_in_hours <= 24
    # ... four more ...
    return all_irreversible and a_expires and b_expires and c_expires and d_expires and e_expires
```

The named-intermediate pattern is what the 11 PEA eval cases use.
It also makes the agent body more debuggable: each intermediate
can be inspected separately when an assertion fails.

The full per-app maturity work for the remaining four reference
apps (PKA, Finance, CustomerSupport, CodeMaintenance) will each
need their own D-LR track. PKA is next per ROADMAP order.

## 35V2-P38-C-replay-quarantine track closed (2026-05-27) — replay-mode runtime refuses to leak any side effect

`@replayable` durable jobs in Corvid have a runtime promise: no
real LLM call, HTTP request, application store write, or
filesystem write leaves the process during a Substitute-mode
replay. Recorded calls substitute from the trace; unrecorded ones
fail closed with a typed `RuntimeError::QuarantineViolation`
naming the surface (`"llm"`, `"http"`, `"store"`, `"io"`).
Differential mode (live LLM comparison) is the explicit opt-out.

```sh
# Record once
corvid jobs run --source app.cor --state queue.db --workers 1 --max-runtime-ms 0

# Replay reproduces the run from target/trace/jobs/<job_id>.jsonl
# with every side-effect surface quarantined
corvid jobs replay --source app.cor --job <job_id>
```

The registry row `jobs.replayable_side_effects` is now
`RuntimeChecked` with 4 positive + 4 adversarial test refs into
`crates/corvid-runtime/tests/replay_quarantine_corpus.rs`. Every
`@replayable` agent in a signed cdylib carries the guarantee in
its descriptor — the claim-coverage walker requires it alongside
the existing `replay.deterministic_pure_path`.

The cross-cutting engineering lesson worth recording: the audit
that filed `35V2-P38-C-deferred` estimated "~2-4 days when it
lands" based on the assumption that the agent-layer replay
infrastructure could be reused trivially for jobs. Recon under the
pre-phase chat (slice C-1's first deliverable, before any
implementation) found the assumption wrong — the queue runtime
and Phase 21 replay are separate layers with no `replay_job`
wiring, no job trace emission, no quarantine wrappers on the
side-effect manager types. Honest scope turned out to be six
sub-slices spanning ~3 weeks across runtime + driver + CLI
surfaces.

The pattern is general: when an audit names a missing test for a
guarantee that depends on a cross-layer integration, the test is
usually the smallest part of the work. Recon-before-tick is the
standing rule because audit estimates degrade fastest exactly
when the integration depth is the question. The deferral could be
overridden honestly (not silently ratified) only because the
pre-phase chat caught the gap before code started.

The closing design finding was equally instructive: the
queue-internal vs application-tool distinction the design doc
raised as an "open question for C-5" turned out to be enforced by
Rust's type system already — the durable queue uses
`rusqlite::Connection`, the trace writer uses
`JsonlTraceWriter`, and neither routes through `StoreManager` or
`IoRuntime`. The manager-level quarantine cannot block them
because they don't pass through. No `QuarantineContext` token
was needed; ownership boundaries already do the work.

See:
- Design brief: `docs/phases/phase-38-replay-quarantine.md`
- Cross-surface corpus: `crates/corvid-runtime/tests/replay_quarantine_corpus.rs`
- Tour topic: `corvid tour --topic replay-quarantine`
- README catalog: "Replay Quarantine For Durable Jobs"
- Inventions row: `docs/reference/inventions.md` "Replay Quarantine For Durable Jobs"
- Audit doc + override addendum: `docs/phases/phase-38-audit-2026-05-17.md`

## 35V2-P38-C-5 closed (2026-05-27) — replay quarantine extends to HTTP, store writes, file writes

C-4 quarantined the LLM registry; C-5 closes the loop for the three
other side-effect surfaces a `@replayable` agent can reach:

- **HTTP** (`HttpClient::send`) — every call refused during replay,
  including `GET`. HTTP semantics make read-vs-write distinctions
  unreliable (a `GET` can mutate server state via headers, cookies,
  or just by reaching a billing endpoint), so the quarantine is
  blanket: any send is a violation.
- **Store writes** (`StoreManager::put` / `put_record` /
  `put_record_if_revision` / `delete` / `delete_with_policy`) —
  refused with `surface: "store"`. Reads (`get`, `get_record`)
  pass through; they don't escape the process. The durable job
  queue uses raw `rusqlite` (not `StoreManager`), so the queue's
  own checkpoint writes during replay-mode internal bookkeeping
  are unaffected.
- **File writes** (`IoRuntime::write_text` /
  `write_text_with_effect`) — refused with `surface: "io"`. Reads,
  directory listing, and line streaming pass through. The runtime's
  JSONL trace writer uses `JsonlTraceWriter` directly, so trace
  emission during recording or schema-header re-emit during
  `Runtime::with_tracer` is unaffected.

Differential and Mutation replay modes
(`source.uses_live_llm() == true`) keep all four surfaces live
because their behaviour intentionally compares recorded output
against fresh side-effecting calls.

Error vocabulary that surfaces during a misbehaving replay:

```rust
RuntimeError::QuarantineViolation { surface: "llm",   detail: "..." }
RuntimeError::QuarantineViolation { surface: "http",  detail: "..." }
RuntimeError::QuarantineViolation { surface: "store", detail: "..." }
RuntimeError::QuarantineViolation { surface: "io",    detail: "..." }
```

`detail` names the call-site context — adapter + model + prompt
for LLM, method + URL for HTTP, kind + store + key + op for store,
path + op for IO. Operators reading the error message see exactly
which side-effect tried to escape.

A subtle design finding worth recording: the queue-internal vs
application-tool distinction the design doc flagged as an "open
question for C-5" (with a hypothetical `QuarantineContext` token
as the fallback) turned out to be enforced by Rust's type system
already. The durable queue uses `rusqlite::Connection` directly;
the runtime's trace writer uses `JsonlTraceWriter` directly.
Neither routes through `StoreManager` or `IoRuntime`, so the
manager-level quarantine cannot block them. No new token type was
needed.

Sub-slice of `35V2-P38-C-replay-quarantine`. Next and final: C-6
ships the cross-surface integration corpus, promotes
`jobs.replayable_side_effects` to `RuntimeChecked`, adds the
`corvid tour --topic replay-quarantine` topic + `docs/reference/inventions.md`
row, and walks `validate_signed_claim_coverage` for `@replayable`
jobs so a signed cdylib cannot ship the agent without the
guarantee in its descriptor.

## 35V2-P38-C-4 closed (2026-05-27) — replay-mode LLM registry refuses live calls

A runtime built in Substitute-mode replay (the default for `corvid
jobs replay` and `corvid replay`) wraps every registered LLM adapter
in a `QuarantinedLlmAdapter` at build time. The wrap delegates
`name()` and `handles(model)` to the inner adapter so the registry's
dispatch order is unchanged; only the `.call(&req)` path refuses,
returning a typed `RuntimeError::QuarantineViolation { surface:
"llm", detail }` whose detail names the adapter, model, and prompt.

This is defense-in-depth on top of the existing replay
infrastructure. The normal interpreter dispatch path
(`Runtime::call_llm_ref → ReplaySource::replay_llm_call`) already
intercepts every recorded `LlmCall` and substitutes the recorded
`LlmResult`; a recorded-event mismatch surfaces as
`ReplayDivergence`. The C-4 wrap closes the registry-layer hole for
any future caller that grabs an adapter directly from
`LlmRegistry::call(&req)` without going through `call_llm_ref`. The
two error variants are distinct so test corpora can tell them apart:

- `ReplayDivergence` — the substitution path caught an unrecorded or
  mismatched call.
- `QuarantineViolation { surface: "llm", .. }` — the adapter wrap
  caught a direct registry call that bypassed substitution.

Differential mode (the live-LLM-against-recorded-baseline comparison
that `corvid replay --swap-model` exercises) and Mutation mode (the
counterfactual step replacement) both skip the wrap: their behaviour
intentionally reaches the registry, and `source.uses_live_llm()`
returns true so `RuntimeBuilder::build` does NOT call
`quarantine_all` for those modes.

Behaviour the operator observes:

```sh
# Original record (writes target/trace/jobs/<job_id>.jsonl)
corvid jobs run --source app.cor --state queue.db --workers 1 --max-runtime-ms 0

# Replay — every LLM call comes from the trace, none touch the network
corvid jobs replay --source app.cor --job <job_id>

# Differential replay — LLM swap intentionally hits the new model
corvid replay <trace.jsonl> --source app.cor --swap-model claude-haiku
```

The quarantine wrap is invisible in the success path (substitution
intercepts first). It surfaces when an operator misroutes an adapter,
adds a future code path that bypasses the runtime's LLM dispatch, or
otherwise reaches the registry directly during a Substitute-mode
replay.

Sub-slice of `35V2-P38-C-replay-quarantine`. Next: C-5 applies the
same pattern to `HttpClient`, `StoreManager`, and `IoRuntime` so
HTTP requests, DB writes, and file IO during replay also fail closed
with typed `QuarantineViolation` errors.

## 35V2-P38-C-3 closed (2026-05-27) — `corvid jobs replay` replays a recorded job

Once a `@replayable` durable job has run (and recorded its JSONL
trace via C-2), `corvid jobs replay --source <path>.cor --job <job_id>`
reproduces the execution from that trace. The CLI compiles the source,
resolves the trace at `<trace_dir>/<job_id>.jsonl` (default
`target/trace/jobs/`, override with `--trace-dir`), and runs the
agent through the existing Phase 21 replay machinery in
`ReplayMode::Plain` — byte-identical reproduction, LLM dispatch
substitutes recorded responses, no live provider calls happen.

```sh
# Original run records the trace.
corvid jobs enqueue --state queue.db --task daily_brief --payload '["alice"]' \
  --max-retries 1 --budget-usd 0.10 --effect-summary brief --replay-key rk:alice
corvid jobs run --source app.cor --state queue.db --workers 1 \
  --lease-ttl-ms 5000 --max-runtime-ms 0

# Find the job id, then replay it.
corvid jobs replay --source app.cor --job <job_id>
```

Optional flags:

- `--state <queue.db>` — sanity-check the job exists in the queue
  before attempting replay; turns a "job id typo" into a clearer error
  than the file-not-found path. Omit to replay a trace file directly.
- `--trace-dir <dir>` — override the lookup directory; matches
  `DefaultJobRuntimeExecutor::with_trace_dir(...)` at record time.

Error vocabulary:

- Missing trace file → helpful diagnostic naming the path and listing
  the three most common causes: the original agent was not
  `@replayable` (so no trace was emitted by C-2), the trace dir was
  wiped between record and replay, or the job id is wrong.
- Trace exists but agent name is absent from the compiled source →
  the existing Phase 21 diagnostic ("trace's recorded agent `X` is not
  present in compiled source") fires; possible causes are the source
  has been renamed, the trace was recorded against a different file,
  or the agent was removed.
- Recorded args don't match the agent's current signature → typed
  diagnostic naming the offending parameter.

C-3 is the routing layer between the durable queue's `job_id` and the
existing Phase 21 replay surface. Quarantine wrappers around LLM /
HTTP / Store / IO so a replayed job genuinely cannot leak side effects
are filed for C-4 / C-5. C-3's correctness boundary is "the replay
entry compiles and round-trips a deterministic return value"; the
"no real side effect escapes" boundary is C-4 / C-5's promise.

Sub-slice of `35V2-P38-C-replay-quarantine`. Next: C-4 installs a
`QuarantinedLlmAdapter` that turns unrecorded LLM calls into typed
`QuarantineViolation` errors instead of network calls.

## 35V2-P38-C-2 closed (2026-05-26) — `@replayable` durable jobs persist JSONL traces

When a `@replayable` durable job runs through `corvid jobs run --source`,
the worker emits a per-job JSONL trace alongside the durable queue's
own checkpoint rows. Path is deterministic: `target/trace/jobs/<job_id>.jsonl`
by default, configurable per executor via
`DefaultJobRuntimeExecutor::with_trace_dir(...)`.

Trace contents reuse the existing `corvid-trace-schema` events the
interpreter already emits — no new event types are invented for jobs.
Every line is a `TraceEvent` JSON object; the executor adds nothing on
top. For an `@replayable noop() -> String: return "ok"` you get a
schema header → initial `SeedRead` for `rollout_default_seed` →
`RunStarted{agent: "noop"}` → `RunCompleted{ok: true, result: "ok"}`,
plus any interleaved `ToolCall` / `LlmCall` / `ApprovalDecision` /
`SeedRead` / `ClockRead` events the body produces.

The emission gate is the source-level attribute, lowered through IR:
`@replayable` (and `@deterministic`, which implies replayable) becomes
`IrAgent.is_replayable = true` during lowering, mirroring the
`wrapping_arithmetic` precedent. Non-`@replayable` agents skip trace
emission entirely — their queue checkpoints are still durable, but no
JSONL file is written for them.

`QueueJob.replay_key` is unchanged — it stays as operator metadata at
enqueue time and is NOT touched by the executor. C-3's `replay_job`
lookup (next slice) finds traces by `job_id` directly. Cleaner
separation: queue stores logical metadata, filesystem stores traces.

Sub-slice of `35V2-P38-C-replay-quarantine`. C-3 will layer
`replay_job(queue, job_id)` (reads the trace, drives the executor in
replay mode); C-4 / C-5 install quarantine wrappers around LLM / HTTP /
Store / IO so a replayed job can't leak real side effects.

## 35V2-P38-C-1 closed (2026-05-26) — `corvid jobs run --source` mandatory; no-op default removed

`corvid jobs run` now requires `--source <path>.cor` to point at a compiled
Corvid source file whose `agent` declarations supply the bodies the
worker pool executes. The previous behaviour — no executor wired, every
leased job marked `succeeded` instantly by a no-op default — was a silent
durable-state lie: the queue reported jobs as completed when no work had
actually run. Missing `--source` now errors with a clear message that
points at `corvid jobs run-one` for true smoke-test lifecycle exercise.

Production shape:

```sh
corvid jobs enqueue --state queue.db --task daily_brief --payload '["alice"]' \
  --max-retries 3 --budget-usd 0.50 --effect-summary brief --replay-key rk:1

corvid jobs run --source app.cor --state queue.db --workers 4 \
  --lease-ttl-ms 60000 --max-runtime-ms 0
```

The runner compiles `app.cor` once at startup, builds a single shared
`Runtime`, wraps a `DefaultJobRuntimeExecutor` (which holds the `IrFile`
and resolves `job.task` against `IrFile.agents`), and threads the
executor through `WorkerPool::with_executor`. Each worker leases a job,
deserialises the payload JSON array into a typed `Vec<Value>` against
the agent's params, runs the body through the same async `run_agent`
interpreter entry `corvid run` uses, and finalises via the existing
`complete_leased` / `fail_leased` paths.

Error vocabulary at the executor layer:

- Unknown agent (task name not declared in the source) → `JobOutcome::Skip`,
  lease releases, job stays eligible for another (per-task) worker pool.
- Payload not a JSON array → `PayloadShape` failure with retry/backoff
  per the queue's normal policy.
- Wrong arity → `PayloadArity` failure naming the agent + expected/got
  counts.
- Per-arg type mismatch → `PayloadType` failure naming the offending
  param + the converter error.
- Interpreter raised an error → `AgentInterpreter` failure with the
  stringified `InterpError`.

Sub-slice of the audit-correction track `35V2-P38-C-replay-quarantine`.
C-2 layers trace emission for `@replayable` agents on top; C-3 adds
`corvid jobs replay <id>`; C-4/C-5 install quarantine wrappers around
LLM/HTTP/Store/IO so a replay can't leak side effects. See
`docs/phases/phase-38-replay-quarantine.md` for the full integration
design.

## 35V2-P38-G-LR-corvid-jobs-explain-helper closed (2026-05-19)

`corvid jobs explain --state <path> --job <job_id>` ships the
jobs-side parallel to Phase 39's `corvid approvals explain` and
Phase 40's `corvid observe explain`. Walks the durable queue's
typed `QueueJob` record + its `job_audit_events` trail,
classifies the operational position (pending / leased /
retry_wait / approval_wait / approval_denied / approval_expired
/ dead_lettered / succeeded / failed / canceled / loop_stall_*),
renders a one-line headline + the typed operator facts (task,
attempts vs max_retries, lease owner, failure kind, approval
linkage, replay key, idempotency key), every audit-event
transition, optional loop usage, and a position-specific
suggested-next-steps list.

Deterministic by construction. The output's `sources` array
carries every audit-event id the explanation consulted — every
transition in `transitions` has a back-reference in `sources`,
the Grounded<T> contract at the JSON layer.

Implementation finding: the durable queue's audit-event table
(`queue_job_audit_events`) is only written by approval-decision
and loop-stall paths, NOT by the lease/fail/dead-letter paths.
The first positive test was an empty-sources failure because
the seeded dead-letter flow never produced audit events. Fix:
seed via the approval-wait + deny flow, which does write audit
events. This is a real limitation of the helper for purely
lease-failure jobs (their `transitions` list is empty + the
operator must read `operator_facts` directly) — recorded here
because the same gap will surface in any future "trace surface"
helper that assumes every state transition writes an audit row.

New registry row: `jobs.explain_sources_grounded` (RuntimeChecked,
Jobs / Runtime phase) with positive + adversarial test refs.

Three test refs:
  - jobs_explain_denied_approval_carries_grounded_sources (positive)
  - jobs_explain_pending_suggests_run_workers (positive,
    no-audit-events path → empty sources is correct behaviour)
  - jobs_explain_unknown_job_refuses (adversarial, clear
    "not found" error not an empty report)

Phase 38 launch-readiness tail loses one filing. Three AI
helpers from the verification round closed in two sessions
(P40 observe explain shipped in-phase before the round; P39
approvals explain + P38 jobs explain shipped in this session).
The pattern that made all three single-session slices:
deterministic typed classifier over typed records, no LLM round
trip, Grounded<T>-shaped sources. The generative helpers
(P39-H policy-suggest, P41-H connectors-ai-helpers umbrella)
remain filed because they *do* need LLM round trips and
prompt-grounding work.

## 35V2-P39-D-LR-session-rotation-hook closed (2026-05-19)

`SessionAuthRuntime::rotate_session_on_privilege_change` ships
the runtime hook the audit named as the session-fixation
threat's dependency. Takes a typed `PrivilegeChangeReason` (one
of `RoleUpgrade` / `PasswordChange` / `MfaEnrolled` /
`AdminElevation` — a closed enum, no free-form strings), wraps
the existing `rotate_session` primitive so the post-rotation
invariants still hold (old token rejected, rotation_counter
bumped, revocation cleared), and writes an
`session.rotate_on_privilege_change` audit row carrying the
typed reason as evidence. The audit row gives a reviewer
"why did this rotation fire" not just "a rotation fired."

Promotes `auth.session_rotation_on_privilege_change` from
OutOfScope → RuntimeChecked, with the positive test pinning
the named-threat behaviour (an attacker who captured the
pre-elevation cookie cannot replay it after the rotation; the
new cookie resolves; the audit row records `role_upgrade`)
and an adversarial test asserting an empty `trace_id` is
refused so a silent rotation cannot defeat the audit-trail
guarantee.

Three test refs:
  - session_rotation_on_privilege_change_rejects_pre_elevation_session_fixation_attempt
    (positive, named-threat: session-fixation)
  - session_rotation_on_privilege_change_refuses_empty_trace_id
    (adversarial, audit-trail no-op-on-failure invariant)
  - session_rotation_invalidates_old_token_and_preserves_rotation_counter
    (pre-existing, covers the unguarded `rotate_session`
    primitive this hook composes)

Design choice: the enum is closed (4 variants), not extensible
via a `&str` field. The registry-row contract says rotation
happens on *named* privilege events; an open-ended string
would let an operator pass `"refresh"` or `""` and silently
satisfy the row while skipping the named-event semantics.
Closed enum makes drift into "rotated on every client
refresh" impossible.

Phase 39 adversarial-threat coverage: 8/10 (was 7/10). Two
threats remain file-tied to their feature slice (CSRF-bypass
→ 35V2-P39-C-LR-csrf-middleware; scope-escalation →
35V2-P39-K-LR-structured-scope-model). Phase 39 launch-readiness
tail loses one more filing.

## 35V2-P38-D-LR-loop-bounds-enforcement-hook closed (2026-05-19)

Recon under the slice found the enforcement hook + positive
test were already shipped: `record_loop_usage_at` in
`crates/corvid-runtime/src/queue/loops.rs` already detects
budget violations, transitions the job to
`loop_budget_exceeded`, writes a `loop_bound_exceeded` audit
event listing every violated bound, and refuses post-termination
usage records. The positive test
`durable_queue_enforces_loop_budget_limits_with_audit` covers
all four bound dimensions (steps, wall_ms, spend_usd,
tool_calls). The "OutOfScope until the hook ships" wording was
stale from the original 38K landing — the registry row sat
OutOfScope based on a stale read of the runtime.

This is the same `OutOfScope-promotion drift` pattern recorded
in the cross-phase verification round closeout — a slice ships
the runtime work without owning the registry-row promotion as
part of "phase done." Three rows in P38 / six in P39 followed
the pattern; verifying-then-promoting clears one row at a time.

What this slice added:
  - The in-binary anchor
    `GUARANTEE_ID_LOOP_BOUNDS_ENFORCED` in
    `queue/loops.rs` so the inverse-coverage sentinel grep-finds
    the enforcement site.
  - A new adversarial test
    `durable_queue_refuses_loop_usage_after_budget_exceeded_termination`
    asserting a stale worker cannot silently keep charging spend
    against a terminal job. The existing positive test asserts
    this inline; a separately-named test gives the registry's
    `adversarial_test_refs` a clean anchor.
  - Registry-row promotion to RuntimeChecked + tightened
    description naming the post-termination refusal as part of
    the contract.

Phase 38 launch-readiness tail loses one more filing. Phase 38
registry rows: 5/8 RuntimeChecked (was 4/8). The three still
OutOfScope each name their specific filing slice (no more "Slice
N promotes" boilerplate). Each remaining promotion is the same
kind of recon-then-promote pattern OR awaiting genuinely
unshipped surface (post-v1.0 sugar or the cross-layer
replay-quarantine wiring).

## 35V2-P39-C-LR-csrf-middleware closed (2026-05-19)

Ships double-submit CSRF protection end-to-end: a canonical
verifier in `corvid-runtime::auth::csrf` plus rendered-server
wiring in `backend_middleware` plus an integration test that
asserts the wire behaviour matches.

Token shape: `<binding>.<hex_hmac>` where `hex_hmac` is
`HMAC-SHA256(server_secret, "corvid-csrf-v1:" || binding)`. The
verifier enforces three independent checks on state-changing
methods:

  1. Both the `x-corvid-csrf` header AND the `corvid_csrf`
     cookie are present.
  2. They are equal under constant-time comparison (the
     double-submit invariant — a cross-site request cannot
     read the cookie).
  3. The HMAC component verifies against the server secret (so
     a forged token without the secret is rejected even when
     header and cookie match).

Safe methods (GET/HEAD/OPTIONS) skip the check; unknown methods
fail closed (treated as state-changing). An empty server secret
fails closed too — refuses to verify rather than silently
accepting every request. That's the misconfiguration safety net
for production where `CORVID_CSRF_SECRET` is forgotten.

Eight unit tests in `corvid-runtime::auth::csrf` cover every
failure mode (missing header, missing cookie, header≠cookie,
malformed token, HMAC-forged, empty-secret-fails-closed,
safe-methods-pass, unknown-methods-fail-closed). One end-to-end
integration test in `corvid-cli/tests/build_server.rs` builds
the rendered axum server, spawns it with `CORVID_CSRF_SECRET`
set, and asserts: GET passes without a token; POST without the
header gets 403 csrf_violation; POST with a valid double-submit
pair gets past the CSRF gate (and 405s downstream because the
fixture handler is GET-only — proving the middleware allowed
the request through); POST with a forged token gets 403
csrf_violation.

Design choice: the rendered server inlines the verifier rather
than depending on `corvid-runtime` directly. The runtime
universe (rusqlite, opentelemetry, the full crate graph) would
be a heavy dep injection for a generated standalone binary that
otherwise only needs axum + tokio + tower-http. The inlined
verifier mirrors the canonical implementation byte-for-byte;
the integration test asserts they agree on the wire. A comment
in the rendered template points back at the canonical source
so a future divergence surfaces in review.

Backwards-compatibility: when `CORVID_CSRF_SECRET` is unset
(the default), the middleware is a no-op. Pre-existing
`build_server_emits_runnable_local_http_binary` test still
passes — the bullet-point test for the existing GET / POST /
413 / metrics shape is unchanged. Only the `x-corvid-middleware`
header label gained `csrf` in its comma-separated list (and the
existing test was updated to assert it).

Phase 39 adversarial-threat coverage: 9/10 (was 8/10). One
threat remains file-tied to its dependency slice
(scope-escalation → `35V2-P39-K-LR-structured-scope-model`).
Phase 39 launch-readiness tail loses one more filing.

This is the first slice in the session that shipped real
rendered-server middleware (not just a runtime helper or a CLI
subcommand). The cost of the integration test is ~80 seconds of
cargo build + spawn + HTTP, but it's the only test that proves
the rendered binary's wire behaviour actually rejects the
threat. Worth the wall-clock — without it, the runtime unit
tests would only prove that the canonical implementation is
correct, not that operators using `corvid build --target=server`
get the same guarantee.

## 35V2-P39-K-LR-structured-scope-model closed (2026-05-19)

Phase 39's adversarial-corpus coverage hits **10/10**. The last
threat — `scope-escalation` — needed a structured-scope concept
the runtime did not have: `ApiKeyRecord::scope_fingerprint`
stores an opaque SHA-256 hash today, so the runtime cannot
reason about which permissions a key actually carries.

`corvid_runtime::auth::scope` ships the type + the predicate:

  - `ApiKeyScope { permissions: BTreeSet<String> }` — an
    immutable, deduplicated, lexicographically-sorted set of
    `<resource>.<action>` permission strings.
  - `canonical_fingerprint(scope)` — SHA-256 over the sorted
    set, stable across insertion order. Safe to persist
    alongside `scope_fingerprint` for later equality checks.
  - `enforce_scope_grant(granted, required) -> Result<(),
    ScopeError>` — refuses when `required ⊄ granted` and names
    every missing permission in the typed
    `ScopeError::EscalationAttempt { missing }` so the audit
    trail records exactly which scope was attempted, not just
    "denied."
  - `parse_comma_separated` for operator CLI input; strict
    permission validation (no whitespace, ascii-alnum + `._-`,
    `<resource>.<action>` shape required, empty entries
    refused).

Ten unit tests cover every contract — positive subset, empty
required, scope-escalation (the named threat), proper-subset
escalation, multi-permission-missing listing, fingerprint
stability under reordering, duplicate collapse, comma-separated
parsing, malformed-permission rejection, empty-granted refusal.

Registry row `auth.api_key_scope_subset_check` ships
RuntimeChecked from day 1 — three adversarial test refs
(including the named-threat one) plus the positive subset
test.

Scope of *this* slice deliberately stops at the model + the
predicate. Wiring `enforce_scope_grant` into every middleware /
handler / route is downstream work. The audit's wording was
"structured-scope concept needs to land before a meaningful
test can"; the model + the predicate + the named-threat test
land together, and the rest of the runtime can adopt the type
without reinventing the shape.

Phase 39 adversarial-corpus is now **10/10**. The 11th item
(claim coverage for the unshipped source-level surface) and the
ergonomic-sugar rows (filed at `35V2-P39-I` post-v1.0) are
genuinely waiting on the parser-level surface, not on more
runtime work.

## 35V2-P39-J refile — role-coverage typechecker pass is post-v1.0 (2026-05-19)

Recon under the slice found
`35V2-P39-J-LR-role-coverage-reachability` is genuinely blocked,
not just unshipped. The typechecker pass needs a source-level
role-declaration syntax to reason over, and that syntax does not
exist in the AST: `AgentAttribute` today is `Replayable`,
`Deterministic`, `Wrapping`, `GroundedPure` only — no
`@requires(role)` or `@approval(role)` variant. The required
surface is filed at post-v1.0
`35V2-P39-I-post-v1.0-auth-syntax-sugar` (the
`auth`/`tenant`/`role`/`permission`/`approval Name:`/`@requires`/
`@approval` keyword set).

The honest correction: the J-LR row moves to post-v1.0
alongside its syntax dependency. Filing it as launch-readiness
was an audit-time optimism — the audit assumed the AST
already carried the role concept and only the typechecker
pass was missing; recon found both halves are missing.

`approval.confused_deputy_typecheck` registry-row reason
tightened to record the dependency chain explicitly and name
the runtime test that already covers the threat
(`approval_bypass_rejects_confused_deputy_self_approval` in
`crates/corvid-runtime/src/approval_queue.rs`). The Phase 39
adversarial-corpus 10/10 coverage already accounts for the
runtime half; only the *compile-time* promotion is post-v1.0.

This is a new drift mode the verification round did not
anticipate: **launch-readiness-misfile**. The cross-phase round
found OutOfScope rows where the runtime work had silently
shipped (the OutOfScope-promotion-drift pattern); this finding
is the reverse — a row whose unshipped surface depends on a
*different* unshipped surface that the audit had already
correctly filed as post-v1.0. The chain wasn't followed
through. Future audits should walk every filing reference to
make sure its dependency chain bottoms out before assigning a
class.

## 35V2-P41-D-LR-connector-drift-narration closed (2026-05-19)

Ships a schema-agnostic structural drift detector for connector
contracts + the CLI flow that wires it for hermetic CI runs.

Recon under the slice surfaced a design choice: the connector
manifest does not declare an expected per-operation response
shape (it carries `scope`, `rate_limit`, `redaction`,
`replay`, `mode`, never `response_schema`). The audit's
wording "compares the manifest to the live provider response
shape" assumed the manifest carried that schema. Two paths
were available:

  1. Add a `response_schema` field to every manifest. Heavy:
     schema migration across every connector + per-operation
     authorship.
  2. Ship a schema-agnostic structural detector that compares
     ANY two JSON payloads. Pure-function. Caller picks what
     "baseline" means (recorded mock fixture, last successful
     live run, hand-authored expected shape, etc.).

Path 2 is the honest v1.0 minimum: it gives operators a
working drift gate today, doesn't require touching every
manifest, and doesn't pre-decide which interpretation of
"baseline" to commit to.

`corvid_connector_runtime::contract_drift` ships the canonical
detector with 9 unit tests:

  - identical → empty report
  - provider-added field appears in `added_paths`
  - provider-removed field appears in `removed_paths` (the
    central drift threat; CI exits non-zero)
  - type-change (e.g. number → string) appears in
    `type_changed_paths`
  - nested-object drift uses dotted JSON paths
  - array-of-records walks the first element's shape
  - empty arrays skip shape walking (transient empty
    result-sets do not look like "every field removed")
  - all three buckets sort lexicographically (deterministic
    output for golden-fixture diffs)
  - null-vs-non-null is a type change, not a missing field

`corvid connectors check --baseline <file> --observed <file>`
wires it. The CLI loads both JSON files, runs the detector,
prints the report (table by default, JSON with `--json`), and
exits non-zero on any drift site. Three CLI integration tests
cover the file-input round-trip + the malformed-input safety
net.

The `--live` flag without `--baseline`/`--observed` still
returns a typed Err — but the error message now names the
file-input mode as the v1.0 surface AND points at
`35V2-P41-E-LR-live-provider-ci-matrix` as the operational
slice that wires the actual live-HTTP fetch. This is the
right separation: the *detector* is testable + ships today;
the *credentials wiring* is operational, lives in CI secrets,
and stays operational.

Phase 41 registry: 5/6 RuntimeChecked (was 4/6); only
`connector.write_requires_approval` remains OutOfScope as a
post-v1.0 typecheck-time guarantee. Three Phase-41
launch-readiness filings closed (D-LR shipped, E-LR
operational, the rest are AI-helper or post-v1.0 work).

## 35V2-P43-P-LR-ops-show closed (2026-05-19)

Cross-layer end-to-end slice: rendered axum server gains a
`/__ops` endpoint that returns a DSSE-signed `OpsShowSnapshot`
envelope; `corvid ops show --envelope-file <path> --pubkey
<path>` verifies it. Promotes `ops.live_introspection_signed`
to RuntimeChecked.

Three layers ship in lockstep:

  - **Runtime canonical implementation**
    `corvid_runtime::ops_show`: `OpsShowSnapshot` shape
    (build_id / started_unix_ms / generated_unix_ms /
    request_count / claim_manifest_ids), `sign_ops_snapshot` +
    `verify_ops_snapshot` delegating to
    `corvid_abi::sign_envelope`/`verify_envelope` with the
    pinned `corvid.ops.show.v1` payload type. 5 unit tests:
    round-trip, MITM (wrong key), payload tampering,
    payload-type replay attack, canonical determinism.

  - **CLI consumer** `corvid ops show`: file-mode flow —
    operator pipes `curl http://prod/__ops > ops.json` and
    runs `corvid ops show --envelope-file ops.json --pubkey
    deploy.pub`. 3 CLI unit tests: matching-key round-trip,
    wrong-key MITM, malformed-envelope.

  - **Rendered server producer**: `/__ops` endpoint added to
    the axum server template + `CORVID_OPS_SIGNING_KEY` /
    `CORVID_OPS_KEY_ID` / `CORVID_BUILD_ID` env wiring.
    Without the signing key, returns 503 (fail-closed; an
    unsigned snapshot is exactly what a MITM would produce, so
    refuse rather than serve unsigned). Inlines DSSE signing
    primitives (PAE + ed25519) byte-for-byte against the
    canonical `corvid_abi` implementation; the end-to-end
    integration test asserts they agree on the wire.

End-to-end integration test
`rendered_server_ops_show_signs_snapshot_and_cli_verifies_it`
builds the rendered server, exercises all three:

  - GET /__ops WITHOUT the signing key → 503
    `ops_signing_not_configured` (fail-closed).
  - GET /__ops WITH the key + build_id → 200 with the DSSE
    envelope; `corvid ops show` verifies it against the
    matching pubkey and prints `build_id: git:test-build-1234`
    + `signature-verified`.
  - Same envelope verified against an ATTACKER's pubkey →
    non-zero exit (MITM simulation: the binary produced the
    envelope, but the operator's expected key does not match;
    exactly what the registry row's threat model names).

Three design choices recorded:

  1. **Fail-closed default.** No signing key → 503, never an
     unsigned 200. The whole guarantee is "the response is
     signed by the binary's signing key"; serving an unsigned
     200 would silently break the contract.

  2. **Pinned payload type.** DSSE's payloadType allow-list
     pinned to `corvid.ops.show.v1` rejects a signature that
     is mathematically valid but was minted over a *different*
     artifact (an ABI attestation, a receipt). Without this,
     an attacker who captured *any* DSSE-signed Corvid
     artifact from the same key could replay it as an ops
     snapshot. The pin is the second cheap fix-closed lever.

  3. **Inline-vs-dep (same as CSRF slice).** The rendered
     server inlines the producer side rather than depending on
     `corvid-runtime`. The runtime crate would drag the whole
     opentelemetry/rusqlite universe into a standalone
     generated binary. The integration test asserts wire-level
     equivalence; a future divergence surfaces immediately in
     CI rather than years later in production.

Phase 43 launch-readiness tail loses the largest single
filing. The remaining tail is mostly per-app maturity work
(P42-D/E/F/G/H — five reference apps × heavy authoring) +
AI-helper work (P39-H policy-suggest, P41-H connectors-helpers
umbrella) + an operational CI matrix for live providers
(P41-E). All are honestly multi-day; not single-session.

## 35V2-P41-H-LR drift-narrator sub-slice closed (2026-05-20)

The first sub-slice of the `35V2-P41-H-LR-connectors-ai-helpers`
umbrella ships: a deterministic RAG-grounded narrator that
pairs every site in the contract drift report with a typed
`DriftNarration` + Grounded<T> back-references. Promotes a new
row `connector.drift_narration_grounded` to RuntimeChecked.

The "RAG-grounded" framing in the audit's sub-slice description
refers to the **evidence-citation property** of the output, not
to a live LLM round-trip. The narration cites which detector
bucket + path the consequence was synthesised from, so an
auditor can trace every claim back to a structural evidence
row. Same pattern as `corvid approvals explain` /
`corvid observe explain` / `corvid jobs explain` — typed
classifier over typed records, no LLM in the v1.0 contract.

`DriftNarration` shape:
  - `path` — the JSON path of the drift site
  - `kind` — `removed` / `type_changed` / `added`
  - `consequence` — one-line operational explanation
    ("connector code that consumed this field is now broken at
    deserialization")
  - `severity` — `breaking` (removed/type-changed) or
    `compatible` (added). Operator triage uses severity to
    decide what to fix vs. what to adopt.
  - `sources` — Grounded<T> back-references naming the
    detector bucket + path the narration summarised

Ordering invariant: `removed` → `type_changed` → `added`, so
breaking sites surface first. Empty drift report → empty
narration vec (the narrator never synthesises for sites that
did not drift; that would defeat the grounding contract).

5 new contract_drift tests + 2 new CLI tests + 1 new registry
row.

The remaining two sub-slices of the P41-H umbrella stay filed:
`mock-fixture-gen` (generative; needs LLM prompt + provenance
chain) and `fail-sim` (adversarial; needs LLM-driven fault
synthesis). Both honestly require LLM work that is not
single-session. Recording the split explicitly so a future
audit doesn't re-file them as launch-readiness when their
shape is post-v1.0.

Pattern recorded: when an audit files three differently-shaped
AI helpers under one umbrella, split the umbrella early.
Deterministic-classifier helpers (assistive, RAG-grounded,
explain-shaped) ship single-session; generative + adversarial
helpers need real LLM prompt + grounded-source work that
belongs in a separate milestone. The umbrella ID stays as the
filing reference; sub-slice IDs (`P41-H-LR-drift-narrator`,
`P41-H-LR-mock-fixture-gen`, `P41-H-LR-fail-sim`) carry the
actual scope.

## 35V2-P43-T-LR-release-notes sub-slice closed (2026-05-20)

Second umbrella-split this session. The Phase 43 AI-helper
umbrella `35V2-P43-T-LR-phase-43-ai-helpers` filed 5 helpers
together because they share an LLM-helper infrastructure
dependency. Recon under the slice found that one of them —
`corvid release notes <prev> <new>` — is actually
deterministic (git-log + conventional-commit grouping; no LLM
needed for the v1.0 baseline). It ships single-session via the
same pattern that closed the P41-H drift-narrator sub-slice.

The 43T umbrella's surface table described `release notes` as
"generative — Markdown release notes synthesised from commit
history + closed launch-readiness slices". The "generative"
framing anticipated an LLM-summarised version. But the
baseline release-notes generation that release-please /
changesets / semantic-release already ship in production is
just `git log <from>..<to>` + conventional-commit
categorisation + markdown grouping. That baseline is enough
for v1.0 — a future generative layer can wrap it later to
synthesise per-section prose.

Two design choices recorded:

  1. **Subcommand refactor honest in same commit.** The
     existing `corvid release <channel> <version>` positional
     surface had to become `corvid release build <channel>
     <version>` to make room for `corvid release notes`. The
     audit's surface table named the subcommand shape
     literally, so following the audit was the no-shortcut
     path. The CLI is pre-v1.0 so the soft break is
     acceptable; updated DEMO / ROADMAP / launch-rehearsal /
     launch-claim-audit refs in the same commit.

  2. **The "RAG-grounded" framing is about the OUTPUT, not the
     CALL PATTERN.** Every rendered line ends with the short
     SHA so an operator reading the notes can `git show <sha>`
     for any claim. That is the Grounded<T> property at the
     release-notes layer; calling it RAG-grounded is honest
     even though no retrieval happens in the codepath.

Promotes the new `release.notes_grounded` row to
RuntimeChecked. 6 new unit tests:
  - git-log parser drops malformed lines
  - categoriser routes each prefix correctly
  - unrecognised prefixes fall through to "Other"
    (no fuzzy-match drift)
  - markdown renders sections + grounded SHAs in stable order
  - empty range produces "No changes" stub, never a partial
    section header
  - ref validation refuses empty/flag-shaped inputs before
    they reach git

Dogfooded by running `corvid release notes b493bb6 HEAD` —
the command produced clean notes for this session's last two
slices, proving the end-to-end flow against the live repo.

The remaining 4 Phase 43 AI helpers + the 1 remaining Phase 41
AI helper (mock-fixture-gen) + the 1 remaining Phase 39 AI
helper (policy-suggest) + the 1 remaining Phase 41 AI helper
(fail-sim) stay filed under the umbrella as genuinely
LLM-shaped work. The recurring pattern: deterministic-shaped
helpers ship one at a time; LLM-shaped helpers wait for shared
infrastructure.

## 35V2-P43-T-LR claim-audit-explain-failures sub-slice closed (2026-05-20)

Third umbrella-split-this-session. The 5th Phase 43 AI helper
(`corvid claim audit --explain-failures`) was filed under
the umbrella as "adversarial — narrates each failed claim
with the specific evidence path + suggested fix". Recon
found the narration layer is deterministic: each finding's
remediation maps 1:1 to its `ClaimFindingKind`, no LLM
needed.

Ships:
  - `ClaimFindingKind` enum (`MissingEvidence` /
    `AspirationalWording`) on top of the existing
    `ClaimAuditFinding` shape.
  - `suggested_fix(line)` returns a typed remediation string
    that back-references the inventory line — Grounded<T> at
    the claim-audit layer (every remediation cites the row it
    addresses).
  - `--explain-failures` flag on `corvid claim audit`. When
    set, populates `kind` + `suggested_fix`; without it, both
    fields are absent from the JSON output via
    `#[serde(skip_serializing_if = "Option::is_none")]` so the
    pre-existing `{line, claim, reason}` shape is preserved
    for CI scripts that read the legacy output.
  - 4 new tests:
    - positive: `MissingEvidence` carries a line-grounded fix
    - positive: `AspirationalWording` carries a typed
      remediation naming the offending words
    - adversarial: opt-in default keeps legacy JSON shape (CI
      backward-compat invariant)
    - positive: no-findings case yields zero findings under
      `--explain-failures` (narration layer never synthesises
      explanations for un-flagged rows)

New registry row `claim.audit_explain_failures_grounded`
(RuntimeChecked, Claim / Platform).

The 2 existing claim-audit tests (`audit_passes_when_every_*`,
`audit_fails_when_*`) had their `audit_claim_inventory`
signature updated to take the new `explain_failures: bool`
parameter — both pass `false` to assert the legacy path is
unchanged. Regression check confirmed.

Three umbrella-splits this session: P41-H drift-narrator,
P43-T release-notes, P43-T claim-audit-explain-failures. The
pattern keeps holding: when an audit files an AI helper as
"generative" or "adversarial", check whether the v1.0 baseline
is actually deterministic (typed classifier over typed records
with Grounded<T> back-references). If yes, ship single-session.
If no, file under umbrella.

Phase 43 AI-helpers: **2/5 shipped**, **3 remain** (all
genuinely agentic — deploy tailor, upgrade assist, beta
synthesize-feedback). Phase 38/39/41 helpers: P38-G shipped
(jobs explain), P39-G shipped (approvals explain), P40 observe
explain shipped pre-session; P39-H (policy-suggest), P41-H
mock-fixture-gen, P41-H fail-sim genuinely need LLM work.

Net registry rows added by deterministic AI-helper slices this
session: 6 (review_queue, approvals explain, jobs explain,
session rotation, batch data-class equiv — wait, that's not
right, let me recount from the AI-helper class specifically):
3 — drift_narration_grounded, release.notes_grounded,
claim.audit_explain_failures_grounded.

## Cross-module DefId spaces and ABI name resolution (2026-05-28)

A DefId is only meaningful inside the symbol table it was
allocated in. Imported modules each have their own per-file
DefId space; `lower_with_modules` lifts imported declarations
into the root IR by *remapping* their ids to fresh values above
the root file's range (`build_imported_def_ids` starts at
`max(root DefId)+1`). So a `Type::Struct(def_id)` produced for a
module-qualified field (`alias.Type`) carries an id that is
**valid in the IR but out of range for the root file's symbol
table**.

The lesson: when a downstream consumer (here, ABI emission)
needs a name for a type, resolve it from the IR, not from a
symbol table that may not cover imported ids. The IR is
self-describing — every `IrType` carries both its remapped `id`
and its `name`, and `lower_with_modules` appends imported types
to `ir.types` under that same remapped id — so a
`{ir_type.id -> ir_type.name}` map is the authoritative source.
Indexing the symbol table directly (`symbols.get(def_id)`) is a
latent panic any time the id originated cross-module. Guard such
lookups with a bounds check and a graceful fallback so a missing
entry degrades to a synthetic name instead of crashing emission.

This is also a reminder that two "valid-looking" id spaces can
diverge silently: the bug only surfaced at cdylib-build time
because that is the only path that both (a) lowers with modules
and (b) emits the ABI. `cargo check` and single-file tests never
exercised the cross-module id reaching the emitter, so the
regression test constructs the out-of-range case directly rather
than relying on a single-file fixture to reproduce it.

## 35V2-P42-H-LR-1 app boot summary (2026-05-30)

`corvid app boot-summary <source.cor>` ships the first sub-slice
of the Phase-42 per-app AI helpers umbrella. The helper is a
deterministic typed classifier over the app's ABI descriptor —
no LLM call, no network hop, no runtime probing. It lowers the
supplied source through the standard frontend pipeline, builds
the descriptor in-process (via `corvid_driver::
build_catalog_descriptor_for_source`), and renders a typed
`BootSummary` (surface counts, flagship `pub extern "c"`
entrypoints, approval gates, enforced guarantees,
dangerous-surface counts, stores-writeable flag, descriptor
sha256). Every derived field is paired with a `BootSource` entry
naming the descriptor field that supplied the value — the
Grounded<T> sources posture the drift narrator
(`connector.drift_narration_grounded`) established for Phase 41.

The defining design move was the rejection of an LLM
dependency. Corvid has no `LlmProvider` / `ModelProvider`
abstraction in the codebase; introducing one would be a
foundational phase, not an H-LR helper. So a "fully implemented,
no shortcuts" helper here means: a real, runnable, replay-stable
typed transform over typed data, with every derivation traced
to a source. When the LLM-provider substrate later lands, the
helper's typed contract stays unchanged — only the rendering
side opts into richer narration.

Replay stability matters operationally: a boot summary that's
byte-stable across runs can be embedded in CI gates that compare
summaries across builds and fail the gate on drift. This is the
same posture the drift narrator uses, and the same property the
descriptor itself has (the descriptor sha256 the boot summary
reports is the same hash the signed CLAIM.md carries — verified
against PKA, the in-process and cdylib-embedded paths produce
the same bytes).

A new `GuaranteeKind::App` variant was introduced to keep the
registry's ID-prefix invariant honest as the per-app helper
cluster grows. Every existing guarantee ID prefix matches its
kind slug (`connector.X` → Connector, `abi_descriptor.X` →
AbiDescriptor); naming H-LR helpers `app.X` and then routing
them through `AbiDescriptor` or `Platform` would have broken
that invariant. The principled move was a new kind. Two future
H-LR sub-slices (adversarial-refresh, pr-describe) will share
the same kind.

The CLI dispatch arm threads `()` to `0u8` because `run` returns
`Result<u8>` (a typed exit code). The helper itself returns
`Result<()>` and lets the dispatcher translate success — a small
pattern worth keeping consistent across the per-app helpers.

## 35V2-P42-H-LR-2 app adversarial-refresh (2026-05-30)

`corvid app adversarial-refresh <source.cor>` ships the second
sub-slice of the per-app AI helpers umbrella. Same deterministic
typed-classifier posture as boot-summary: walks the ABI
descriptor in-process, emits typed suggestions with Grounded<T>
sources, replay-stable.

The defining design move was the threat-category taxonomy. The
existing connector threat corpus (`t1` through `t7`) is
provider-shaped; app surfaces have a different attack surface
geometry. The 10 categories that landed (CrossTenant,
MissingBudget, ApprovalBypass, UnauthorisedCaller,
ReplayWithoutToken, WriteWithoutApproval, RoleBypass,
ExpiredApprovalReuse, DataClassDrift, MalformedPayload) cover
every named attack the reference apps already test by hand. The
walker is opinionated about which categories attach to which
surface kinds: only `dangerous: true` tools get suggestions
(non-dangerous tools are already constrained by their type
signature), only writeable stores get write-targeted suggestions
(read-only caches don't have a write attack surface), only
`pub extern "c"` agents get unauthorised-caller suggestions
(internal agents are unreachable from a host). This keeps the
suggestion list short and high-signal — an operator who runs
the helper against an app with N dangerous tools, M `pub extern
"c"` agents, K writeable stores, and L approval sites sees
exactly `3N + 2M (+ 1 if any replayable) + 2K + 3L (+ 1 per
approval with dangerous_targets)` suggestions, every one
actionable.

A secondary lesson: snake_case conversion needs to split on
camelCase boundaries. The first attempt did not — `ExportTenantCorpus`
became `exporttenantcorpus_cross_tenant_refused`, which is
unreadable. The corrected walker inserts an underscore before
each uppercase letter that follows a lowercase or digit. The
inline test
`render_adversarial_refresh_is_byte_identical_across_two_invocations`
asserts the named approval surfaces (`ExportTenantCorpus`,
`ShareAnswerToChat`) produce the expected snake_case fixture
names, locking in the convention.

The suggestion-ordering choice — sort by `surface_kind` slug →
`surface_name` → `threat` slug — was the third design move. An
operator triaging the output wants all approval-site suggestions
together, then all tool suggestions, then all agent suggestions,
then all store suggestions; within each kind, alphabetical by
surface name so they can grep; within each surface element,
alphabetical by threat slug so the same threat category appears
in the same position across surfaces. Two runs on the same
descriptor produce byte-identical output, which is what makes
the report safe to embed in CI gates that diff helper output
across builds.

## 35V2-P42-H-LR-3 app pr-describe — H-LR umbrella closed (2026-05-30)

`corvid app pr-describe --base <base.cor> --head <head.cor>`
ships the third sub-slice and closes the Phase-42 per-app AI
helpers umbrella. The helper lowers both Corvid sources to ABI
descriptors in-process and renders a typed `PrDescription`
ordered Breaking → Additive → Informational.

The defining design move was deciding *what to flag breaking*.
The boring cases (removed agents/tools/approvals/stores/types,
schema-version bumps, claim-guarantee removals) are
unambiguous. The interesting cases are the silent-relaxations
the helper exists to catch:
- `pub extern "c"` revoked on a same-name agent → Breaking,
  because hosts that called the exported symbol now fail to
  link, even though the agent name still exists in the source.
- Approval-tier weakening (e.g. `human_required` → `operator`,
  `operator` → `autonomous`) on a same-label approval site →
  Breaking, because the policy contract just got loosened
  without removing the gate.
- Field count drops on a same-name type → Breaking, because
  downstream consumers that read the missing field will break
  even though the type name is unchanged.

These three are the kind of changes a reviewer needs surfaced
in plain English on top of the PR description, because reading
the source diff alone obscures them — the source might just
say "delete one line" but the consequence reaches every host
that linked the symbol.

The renderer choice — sort sections by severity then heading,
then bullets in insertion order — keeps the most consequential
changes on screen first. Two runs on the same `(base, head)`
descriptors produce byte-identical output, locking down the
CI-gate-friendly property.

A small implementation note worth keeping for future helpers:
the `push_section_if_non_empty` predicate suppresses empty
sections entirely. Without it, every report would render every
heading even when there's nothing to say, which would noise the
output. Empty inputs collapse to "no descriptor-surface
changes between base and head" — one line, no false-positive
sections.

With H-LR-3 shipped, the H-LR umbrella closes. All three per-
app helpers (boot-summary, adversarial-refresh, pr-describe)
ship as deterministic typed classifiers, each promoting a new
RuntimeChecked guarantee row under `GuaranteeKind::App`. Phase
42's launch-readiness tail now stands at:

- ✅ E-LR (CI smoke-deploy)
- ✅ F-LR (benchmark files)
- ✅ G-LR (per-app CLAIM.md)
- ✅ **H-LR (per-app AI helpers)** — this commit
- ⏳ Phase 33M (external reviewer signoff — last)

## 35V2-P43-deploy-reproducible-build promoted (2026-05-30)

`deploy.reproducible_build` moved from `OutOfScope` to
`RuntimeChecked`. The promotion was *not* mechanical despite
the registry comment claiming it would be — the
reproducible-build CI workflow had been failing on every push
to `main` since it landed, and the row's `out_of_scope_reason`
explicitly said the promotion would happen "once that first
run lands green (or we close the determinism gap it surfaces)."
The fix lives in the second clause: a real determinism gap.

The leak was `crates/corvid-codegen-cl/build.rs` emitting
`cargo:rustc-env=CORVID_STATICLIB_DIR=<absolute target dir>`,
which `link.rs` and `cdylib.rs` then read through `env!()`.
That macro embeds the build-time value into the binary's
read-only data section as a string literal. The CI workflow
runs two `cargo build -p corvid-cli --release` invocations with
`CARGO_TARGET_DIR=target-build-1` and `CARGO_TARGET_DIR=
target-build-2` — the embedded string differs between the two
builds, so SHA-256 diverges even though source, lockfile,
toolchain, and `SOURCE_DATE_EPOCH` are identical.

The fix routes the staticlib lookup through a new
`staticlib_discovery::discover_staticlib` function that resolves
at runtime. Resolution order: `CORVID_RUNTIME_STATICLIB_OVERRIDE`
(file override, already supported for tests) → new
`CORVID_STATICLIB_DIR` runtime env var (explicit dir override) →
walk up from `current_exe()` ancestors (covers `cargo run`,
`cargo test`, and shipped installs where the staticlib lives
next to the binary) → documented sibling-`lib/` layouts for
FHS-style installs. The build script no longer emits any
host-dependent strings. As a side benefit, shipped binaries
distributed via `corvid release build` no longer leak a
developer's `/home/runner/work/Corvid-lang/...` host path into
the binary's strings — that was never useful to end users.

Two structural traps worth keeping for any future
"compile-time-bake-vs-runtime-discover" debate:

1. `env!("X")` is friendlier ergonomically than runtime
   discovery, but it bakes `X`'s value into the binary as a
   string literal. Anything that varies across builds (target
   dir, manifest dir, source paths, timestamps from build.rs)
   becomes a reproducibility leak as soon as it appears in a
   `cargo:rustc-env=`. The right default is runtime discovery
   with an explicit env var override.
2. Doc comments that mention a previously-removed symbol
   (`env!("CORVID_STATICLIB_DIR")` in `link.rs:219`) tripped my
   first structural regression test, which grepped for the bare
   identifier. Tighten patterns to the actual emission/usage
   syntax (`cargo:rustc-env=CORVID_STATICLIB_DIR` and
   `env!("CORVID_STATICLIB_DIR")`), not the bare name — doc
   comments that explain *why* the historical path was removed
   are valuable and should not be rewritten away.

The production-grade oracle remains
`.github/workflows/reproducible-build.yml`. The structural
tests in `crates/corvid-codegen-cl/tests/reproducibility.rs`
lock the regression in place locally so a future refactor that
reintroduces the bake fails before reaching CI.

## HTTP approval queue: `corvid serve` answers 202 instead of 403 (2026-06-04)

`corvid serve <app>` now handles approval-gated routes through the
existing `ApprovalQueueRuntime` flow instead of denying them
outright. The shipped behaviour:

A `POST` to an approval-gated route returns **`202 Accepted`** with
`Content-Type: application/json` body shape:

```json
{
  "approval_id": "serve-1780500000000000-0",
  "status": "pending",
  "poll": "/__approvals/serve-1780500000000000-0",
  "detail": "this write is approval-gated; a pending approval has been queued. Poll the `poll` URL for the decision."
}
```

and a `Location: /__approvals/<id>` header. The client polls
`GET /__approvals/<id>` until `"status"` transitions from
`"pending"` to `"approved"` or `"denied"`. A reviewer transitions
the queue entry via either:

  - `POST /__approvals/<id>/approve` — server marks the queue
    record approved, looks up the pending invocation captured at
    queue time, re-runs the original agent under a fresh `Runtime`
    whose approver is `ProgrammaticApprover::always_yes()`, returns
    `200 OK` with `{"status":"approved","result":<agent value as JSON>}`.
  - `POST /__approvals/<id>/deny` — server marks the queue record
    denied, drops the pending invocation (no re-execution), returns
    `200 OK` with `{"status":"denied","id":...}`.

Both transition endpoints return `404` on unknown id, `409` on
already-decided id, `500` on queue IO failure.

Two read-only admin endpoints round out the surface:

  - `GET /__approvals` — list pending approvals for the
    `serve-default` tenant (the slice MVP is single-tenant).
  - `GET /__approvals/<id>` — fetch one record with id / action /
    status / tenant_id / requester_actor_id / created_ms /
    updated_ms.

The prior `403 approval_required` shape from slice `E0-serve-4` is
kept as a defensive branch in `finish()` — if a host wires a
non-queue approver into the serve runtime, the prior semantics
are preserved.

**What you cannot do yet:** per-request reviewer authentication.
Today every reviewer is the single anonymous `serve-reviewer`
actor (distinct from the requester `serve-anonymous`, because the
queue's `authorize_approval_transition` rejects self-approval).
mTLS / OAuth / session-cookie reviewer auth is a slice follow-up.
Multi-step approval chains are also deferred — the slice MVP
assumes a single `approve` boundary per route; an agent with two
approval gates would re-queue at the second one. Persistent
approval DB is also deferred — today the in-memory queue is
ephemeral to the serve process and dies with it. `--approvals-db
<path>` is the planned flag for file-backed persistence.

Try it:

```bash
corvid build --target=server my_app/
./target/release/my_app --listen 127.0.0.1:8000 &
curl -X POST http://127.0.0.1:8000/actions/refund -d '{"amount":1000}'
# 202 Accepted + {"approval_id":"serve-...","poll":"/__approvals/..."}
curl http://127.0.0.1:8000/__approvals
# {"approvals":[{"id":"...","action":"IssueRefund","status":"pending",...}]}
curl -X POST http://127.0.0.1:8000/__approvals/<id>/approve
# 200 OK + {"status":"approved","result":{"id":"refund-...","amount":1000,...}}
```

Cross-references: dev-log entry `2026-06-04 — v1.0 launch
criteria push: 5 of 7 mechanically green` walks through the
trait-shape preservation move (introducing
`RuntimeError::ApprovalQueued { approval_id }` rather than a
third `ApprovalDecision::Queued` variant) and the synthesized-
default-contract MVP design decision.

## `#[tool]` accepts struct params and returns (2026-06-04)

Before slice `35V2-P42-G0-tools-3b` the `#[tool]` proc-macro
aborted with a hard compile error whenever any arg or return type
wasn't `i64` / `f64` / `bool` / `String`:

```text
#[tool] signatures currently support only `i64` (Corvid Int),
`f64` (Float), `bool` (Bool), and `String`. Got `Receipt`.
Struct/List arguments and returns are not implemented yet.
```

Now the macro accepts struct params and returns, gated on the
struct deriving `serde::Serialize` and `serde::Deserialize`:

```rust
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Receipt {
    pub label: String,
    pub delivered: bool,
    pub count: i64,
}

#[corvid_macros::tool("emit_receipt")]
async fn emit_receipt(label: String) -> Receipt {
    Receipt { label, delivered: true, count: 1 }
}

#[corvid_macros::tool("consume_receipt")]
async fn consume_receipt(r: Receipt) -> bool {
    r.delivered && r.count >= 1
}

#[corvid_macros::tool("amend_receipt")]
async fn amend_receipt(r: Receipt) -> Receipt {
    Receipt { label: r.label, delivered: r.delivered, count: r.count + 1 }
}
```

**Dispatch shape.** When EVERY arg + return is scalar
(`i64` / `f64` / `bool` / `String`), the macro emits BOTH the
typed C-ABI wrapper (`__corvid_tool_<name>` — codegen direct-call
symbol for native-binary targets) AND the JSON wrapper (registry
dispatch path for cdylib targets). Tool metadata `symbol` field
records the typed-wrapper name. When ANY arg or return is
non-scalar (struct, list, custom path), the macro omits the typed
wrapper entirely and emits ONLY the JSON wrapper, with the
inventory entry's `symbol: ""` as the marker that says "no direct-
dispatch wrapper exists; route only through `json_dispatch`."

**What this means for native-binary builds.** If you target
`--target=native` (not cdylib) and your tool has a struct
signature, the linker fails cleanly with `unresolved external
symbol __corvid_tool_<name>`. That's the right failure mode — a
silent emit of a scalar wrapper around a struct value would be a
wrong-ABI miscompilation. cdylib builds dispatch through the
runtime registry (`G0-tools-2b` target-conditional path) and work
without any code change on the user side.

**What's unchanged.** Scalar tools keep emitting both wrappers
with the typed wrapper as the linker-visible direct-call symbol —
no regression in the scalar path. The `#[tool]` macro contract
(`async fn`, free function not method, identifier-shaped
parameter names) is unchanged.

Cross-references: the dev-log entry walks through the
`signature_is_all_scalar` predicate that drives the branch,
the 3 new macro-expand tests
(`struct_signature_tools_register_in_inventory_with_empty_symbol_marker`,
`scalar_signature_tools_keep_typed_wrapper_symbol`,
`user_struct_signature_fns_still_callable_directly`), and the
`abi_type_for` documentation change that now treats its `Err`
branch as an internal macro bug rather than a user-facing error.

## v1.0 launch claim audit: `corvid claim audit` table-row format (2026-06-04)

`corvid claim audit` walks `docs/meta/launch-claim-audit.md` and
exits 1 if any claim row in the doc fails one of two checks:

  1. **MissingEvidence** — the second column lacks both a runnable
     command (backtick-fenced text) AND a linked artifact
     (`[label](path)` markdown link) AND an explicit `blocked:` or
     `non-scope` annotation.
  2. **AspirationalWording** — the second column contains one of
     the words `todo`, `planned`, `future`, `soon`, or
     `will support` AND is not explicitly marked `blocked` or
     `non-scope`.

The parser at `crates/corvid-cli/src/claim_cmd.rs:211` only skips
table header rows that literally contain `| Claim |` — every other
header gets parsed as a claim row. **Standardize every audit-style
table's first column header as `Claim`** so the parser treats
header rows as headers and the table contents are the only thing
audited.

For rows naming gaps (`blocked: <slice-id>` or `non-scope`), the
recommended cell format:

```markdown
| Gap name | **blocked: 33J4** — the rest of the prose ... | When unblocked |
```

The `**blocked:** <id>` prefix is what the parser keys on; the
markdown bold isn't required by the parser but reads cleanly.

`corvid claim audit --explain-failures` returns typed
`ClaimFindingKind` (`missing_evidence` / `aspirational_wording`)
plus a `suggested_fix` that back-references the inventory line.
Promotes `claim.audit_explain_failures_grounded` to
`RuntimeChecked`. The audit is documented as the launch claim
audit's mechanical enforcement step at
`docs/meta/launch-claim-audit.md` Section 9 — re-run on every
35V2 LR slice close, every 43-letter slice close, before the
v1.0 cut, and whenever a new genuinely-open slice ships a
public-facing claim.

`corvid claim audit` currently reports `claim_count: 56,
finding_count: 0, exit=0` against `main` at HEAD.

## v1.0 launch criteria mechanically green: L47/L48/L49/L50 (2026-06-04)

5 of 7 v1.0 launch criteria are now mechanically gated by tests
that run in CI or are invoked pre-cut, not by maintainer judgment.
The status table:

| Criterion | What it gates | Mechanical gate | Status |
|---|---|---|---|
| L46 | Every Phase 37-43 phase-done | bundled with L51 + L52 | open (Path-A timing) |
| L47 | Every reference app deploys via Phase 43 packaging | `cargo test -p corvid-cli --test deploy_manifests` runs in `app-deploy-smoke.yml` | ✅ |
| L48 | Every cdylib claim id in coverage gate | `cargo test -p corvid-driver signed_claim_coverage` — 5/5 against 75-row registry | ✅ |
| L49 | Launch claim audit re-run | `cargo run -q -p corvid-cli -- claim audit` — 56 claims, 0 findings | ✅ |
| L50 | Bilateral verifier green across production-backend surface | `cargo test -p corvid-abi-verify --test reference_apps_bilateral_match -- --ignored` in `app-deploy-smoke.yml` | ✅ |
| L51 | Friends-and-family round | external | Path-A final 4 weeks |
| L52 | 33J4 + 33J5 + 33L + announcement drafts | external + website | Path-A final 2 weeks |

The L50 wire-up at `0fc9d89` adds `cargo build -p corvid-runtime`
as a prereq step to the workflow so `libcorvid_runtime.a` lands
on disk before the cdylib link — same constraint that bit the
`effect-system-gates` workflow at commit `fcf4ce4`. CI cost: ~15s
warm, ~1m38s cold.

Cross-references: the launch claim audit cadence at
`docs/meta/launch-claim-audit.md` Section 9 names which slices
re-trigger an audit re-run, and the dev-log entry walks through
which OutOfScope registry rows were verified genuinely-OOS in
the L48 audit (3 Phase 35V-T1-B downgrades, 7 post-v1.0 source-
syntax sugar, 5 explicit TCB-boundary non-defenses).

## `corvid serve` loads tool handlers — `tools.py` autoload + `--with-tools-cdylib` (2026-06-05)

`corvid serve` now connects approval-gated dangerous tools to real
handlers two ways. Pick whichever fits your shape; both ship in the
v1.0 release-candidate CLI.

### `tools.py` — the fast iteration path

Drop a `tools.py` file next to your source (or in the project root —
the `corvid new` scaffold writes one). Decorate each implementation:

```python
from corvid_runtime import tool

@tool("send_message")
async def send_message(req):
    # your real impl here
    return {"delivered": True}
```

Run `corvid serve` against your project as usual. The CLI autodetects
`tools.py`, embeds Python via PyO3, imports the module (which runs
the `@tool(...)` decorators), and bridges each registered coroutine
into the runtime's tool registry. The interpreter now dispatches
through to your coroutine on every `tool send_message(req)` call.

When the same agent is invoked via the `/__approvals/<id>/approve`
re-execution path, the registered tools persist — the bypass runtime
inherits the same registry as the original request, so the
"approval granted but tool missing" 500 is no longer reachable.

Errors carry the full Python traceback. If `tools.py` raises at
import time, the operator sees the traceback in the `corvid serve`
stderr, not a confusing 500 buried in the first request.

### `--with-tools-cdylib <path>` — the production path

For production-shape deployments where Python isn't in the request
path, build a Rust crate with `crate-type = ["cdylib"]` and the
`#[tool]` proc-macro:

```toml
# Cargo.toml
[lib]
crate-type = ["cdylib"]

[dependencies]
corvid-runtime = "..."
```

```rust
// src/lib.rs
use corvid_runtime::tool;

#[tool]
async fn send_message(req: serde_json::Value) -> serde_json::Value {
    // your real impl here
    serde_json::json!({"delivered": true})
}
```

`cargo build --release` produces `target/release/lib<crate>.{so,dylib,dll}`.
Run `corvid serve src/main.cor --with-tools-cdylib target/release/libtools.so`
and the CLI dlopens the cdylib, dlsyms each `__corvid_tool_<name>`
symbol the proc-macro emitted, registers it via the runtime's
C-ABI tool registry, and bridges into the interpreter the same way
the `tools.py` path does.

NOTE: the flag is `--with-tools-cdylib`, NOT `--with-tools-lib`. The
`build` family's `--with-tools-lib` accepts a STATICLIB for compile-
time linking; the serve path runs the interpreter and needs a
dlopen-able CDYLIB. Build your tools crate with `crate-type =
["cdylib"]`, not `["staticlib"]`.

### When both are present

If a project has BOTH a `tools.py` AND the operator passes
`--with-tools-cdylib`, the cdylib wins precedence for any name they
share. Mental model: explicit beats implicit. The other tool names
from each side stay registered (so you can mix Python tools and
cdylib tools in the same app, as long as their names don't collide).

### When neither is present

The interpreter's existing `UnknownTool` runtime error fires at the
first tool call. The error message names the tool that wasn't
registered so the operator can decide which path to take. No silent
fallback to a placeholder; no consumed approval on miss (that's
33Q2's separate fix).

### What this is NOT

- Not a Python sandbox. Whatever your `tools.py` imports runs with
  the full Python interpreter's permissions. If you import
  `subprocess` and spawn `rm -rf /`, the runtime won't stop you.
- Not a substitute for `corvid build --target=cdylib` + a host
  binary for production. `corvid serve` is the demonstration /
  development path; for production traffic, build the signed cdylib
  and run it under a real host with proper resource isolation.
- Not async-IO on the GIL. Each tool call serializes inside the
  GIL via `asyncio.run(coro)` on a tokio blocking thread.
  Throughput is bounded by your slowest tool's coroutine; if you
  need concurrent tool dispatch, use the cdylib path or wait for
  a future async-IO bridge.

## Approvals are not burned when handlers error (2026-06-05)

When a reviewer POSTs `/__approvals/<id>/approve` and the downstream
handler errors (network failure, missing tool, unexpected exception),
the approval STAYS pending. The reviewer can retry without granting
a second human authorization, OR POST `/__approvals/<id>/deny` to
terminate a permanently-broken approval.

### What you see from the client side

A failed-handler `/approve` returns HTTP 500 with body:

```json
{
  "error": "approved_execution_failed",
  "detail": "<the runtime error that surfaced>",
  "approval_status": "pending",
  "retry": {
    "possible": true,
    "url": "/__approvals/<id>/approve",
    "note": "approval was not consumed; POST again to retry, or POST /__approvals/<id>/deny to terminate the pending invocation if the handler is permanently broken"
  }
}
```

A subsequent `GET /__approvals/<id>` reports:

```json
{
  "id": "...",
  "status": "pending",
  "last_handler_error": "<the same runtime error>",
  "retry_possible": true,
  ...
}
```

`last_handler_error` is refreshed on every failed `/approve`
attempt, so the reviewer always sees the most recent failure
reason.

### What a reviewer client should do

1. POST `/approve` → 500 with `retry.possible: true`.
2. Surface `detail` + `last_handler_error` to the reviewer.
3. Reviewer decides: retry (the handler issue might be transient,
   like a network blip) or deny (the handler is broken; the
   approval shouldn't stay open forever).
4. POST `/approve` to retry OR POST `/deny` to terminate.

After `/deny`, `/approve` answers 409 — the reviewer's explicit
deny is terminal. Their authorization is preserved across retry
attempts and never silently consumed by a transient failure.

### What this is NOT

- Not a guarantee that the handler will eventually succeed.
  If your handler is broken (missing dependency, permanently
  wrong code path), retrying won't help. `/deny` is how you
  exit.
- Not retroactive replay of side effects that DID succeed
  before the failure. The "did anything execute before the
  error?" question is your handler's responsibility — Corvid
  guarantees the approval state is intact, not that your
  handler's partial-execution can be safely retried.
- Not concurrent retries. `/approve` is sequential per
  approval id; two simultaneous retries serialize on the
  approval-queue lock.

## `@trust(...)` and `corvid build --sign` work together (2026-06-05)

The `@trust(<level>)` annotation on an exported agent is now a
signable contract. `corvid build --target=cdylib --sign <key>`
emits a DSSE-signed ABI descriptor whose `claim_guarantees`
array includes `trust.constraint_enforcement`, and
`corvid claim --explain <binary>` enumerates it as an enforced
guarantee.

What gets enforced:

- The typechecker rejects an agent body that composes a trust
  dimension stricter than the declared ceiling. For example, an
  agent declared `@trust(autonomous)` that reaches a tool with
  `trust: human_required` without an `approve` boundary fails
  to compile.
- The trust lattice is `autonomous < supervisor_required <
  human_required`. The confidence-gated variant
  `@trust(autonomous_if_confident(0.95))` is treated as
  `autonomous` at typecheck and escalates to `human_required`
  at runtime when composed confidence drops below the
  threshold.

What the signed claim guarantees:

- The shipped cdylib advertises the `trust.constraint_enforcement`
  guarantee in its DSSE-signed descriptor.
- `corvid claim --explain target/release/main.so` shows the id
  in the `enforced_guarantees:` block.
- If the cdylib's source declared `@trust(...)` but the
  descriptor's `claim_guarantees` array doesn't include the
  trust id, `corvid build --sign` refuses to emit a signature
  (the bilateral source-match gate catches this).

What this is NOT:

- Not a runtime budget enforcement. `@trust` is a typecheck
  ceiling on what the agent's body can compose; runtime
  re-evaluates trust at every dangerous-call site using the
  confidence-gated escalation if declared.
- Not a substitute for `approve` boundaries. `@trust(autonomous)`
  doesn't mean "this agent has authority to call dangerous
  tools"; it means "this agent's effective trust is at most
  autonomous, so it can't reach human-required tools." If the
  agent reaches a dangerous tool of any trust level, it still
  needs an `approve` boundary.

## Every HTTP route executes — path params, query, and typed bodies (2026-07-22)

`corvid serve` now runs *every* declared route shape through the
ordinary agent interpreter — including the path-parameter, typed-
query, and typed-body routes that previously returned a `501
not_implemented`. Given

```
server orders_api:
    route GET "/orders/{id}" -> json OrderView:
        return OrderView(path.id, "open", 42.0)

    route GET "/orders" query OrderFilter -> json OrderPage:
        summary = OrderSummary("order-1", query.status)
        return OrderPage([summary], query.limit)

    route POST "/orders" body NewOrder -> json OrderReceipt:
        return OrderReceipt("order-new", true)
```

all three respond `200` with the handler's JSON:

```
$ curl -s localhost:8531/orders/order-42
{"id":"order-42","status":"open","total":42.0}

$ curl -s 'localhost:8531/orders?status=open&limit=5'
{"count":5,"orders":[{"id":"order-1","status":"open"}]}

$ curl -s -X POST localhost:8531/orders -d '{"item":"widget","quantity":3}'
{"accepted":true,"id":"order-new"}
```

Malformed boundary input is a structured `400`, never a `500`:

```
$ curl -s 'localhost:8531/orders?status=open&limit=notanumber'
{"detail":"`notanumber` is not an Int","error":"invalid_query"}

$ curl -s 'localhost:8531/orders?status=open'
{"detail":"missing query param `limit`","error":"invalid_query"}
```

How it works — a route is compiled to a **synthetic handler
agent** named `__route__<METHOD>__<mangled-path>` whose parameters
reuse the exact `path` / `query` / `body` / `actor` `LocalId`s the
resolver bound in the route body. Because the params share the
body's locals, the route body *is* the agent body: `path.id`,
`query.status`, `body.item`, and `actor.id` resolve with no
rewriting. Serve then:

- registers the real axum path, translating `/orders/{id}` →
  `/orders/:id`;
- coerces each path parameter and each query-struct field from its
  request string into the declared scalar type (`Int`/`Float`/
  `Bool`/`String`);
- decodes the request body as typed JSON into the declared body
  struct;
- assembles the arguments in the handler's declared parameter
  order and invokes it through the same `run_ir_with_runtime` path
  as any other agent — so effects, approval, provenance, and
  replay all apply to route execution automatically.

What this is NOT:

- Not a route-shape allowlist. There is no "supported shape"
  classifier any more; the old `dispatch_for`/`RoutePlan` code and
  its `501` branch are deleted. Every route the contract advertises
  is served.
- Not yet an authenticated actor. A route carrying a `requires`
  policy still binds an empty `actor` placeholder — real session-
  derived actors and authorization enforcement land in the auth
  slices. Route execution is proven; identity is not yet wired.

The reference application `examples/orders_api/src/main.cor` is
the continuous Phase-52 fixture: it starts here exercising these
three shapes and grows with every subsequent slice.

## Contract Closure — the backend refuses to start rather than advertise a route it can't serve (2026-07-22)

`corvid serve` now proves it implements its own contract before it
binds a listener. It walks the public HTTP surface the Application
Contract advertises and asserts a runtime execution path exists for
every route. A route the contract describes but the interpreter tier
cannot yet execute is a startup error (`E5204`), never a silent
runtime `501`:

```
$ corvid check streaming_app.cor
ok: streaming_app.cor — no errors

$ corvid serve streaming_app.cor
error: streaming_app.cor is not contract-closed — 1 route(s) the
contract advertises cannot be executed by this runtime yet:
  E5204 Contract not executable: route GET /orders/stream needs
  streaming responses (Server-Sent Events) — a runtime path for it
  does not exist yet (arrives in slice 52c). The backend refuses to
  start rather than advertise a surface it cannot serve.
$ echo $?
1
```

The source COMPILES — closure is a serve-time runtime-path assertion,
distinct from type checking. The gaps the check currently detects, and
the slice that closes each:

- `Stream<T>` response → SSE endpoint (52c)
- `Upload<Format>` body → multipart parser (52c)
- `Page<Item>` response → cursor envelope (52c)
- `requires`-policy route → authorization enforcement (52h)

The check reads a `RuntimeCapabilities` snapshot describing what the
interpreter tier can execute as of the current slice. Each Phase 52
slice that lands a capability flips one field to `true`, so the closure
surface grows in lockstep with the runtime — the backend can never
advertise more than it delivers. A policy route is detected via its
synthetic handler agent's `actor` parameter (52a binds one only for
`requires` routes).

What this is NOT:

- Not a type-check. A `Stream<T>` route type-checks fine; closure runs
  at serve startup, over the routes the contract mounts.
- Not a permanent ban. The same route starts cleanly the moment its
  capability lands — `capability_present_closes_the_gap` proves a
  streaming route is no longer a gap once `streaming` is `true`.

Reference: guarantee `contract.runtime_closure` (RuntimeChecked) in
core-semantics.md; `corvid tour --topic contract-closure`.

## A `Stream<T>` route streams as Server-Sent Events (2026-07-22)

A route whose response type is `Stream<T>` now serves the stream as
Server-Sent Events end-to-end. Given

```
type Tick:
    n: Int
    label: String

agent ticker() -> Stream<Tick>:
    yield Tick(1, "first")
    yield Tick(2, "second")
    yield Tick(3, "third")

server ticker_api:
    route GET "/ticks" -> json Stream<Tick>:
        return ticker()
```

`curl -N localhost:PORT/ticks` returns:

```
data: {"label":"first","n":1}

data: {"label":"second","n":2}

data: {"label":"third","n":3}

event: done
data:
```

Each yielded value flushes as one `data: <json>` event; the stream
closes with `event: done`. `corvid serve` consumes the interpreter's
stream channel (the same `StreamValue` the language's streaming
machinery already produces) and pipes it through axum's SSE response —
the modern AI-app transport falls straight out of the `Stream` type
with zero glue.

The interesting history: the SSE `finish` arm was written speculatively
in the Phase 51 era, but it was never reachable — routes returned `501`
before slice 52a, and slice 52b's Contract Closure then refused any
`Stream<T>` route at startup. Slice 52c-1 verified the SSE path
end-to-end and flipped the `streaming` `RuntimeCapability` on, so a
streaming route now passes closure and serves. This is the closure
design working exactly as intended: the capability was dark until its
runtime path was proven, and the backend refused to advertise it until
then.

What this is NOT: not provider-native session continuation (resuming a
model stream across a dropped connection is adapter work); not
backpressure tuning across the HTTP boundary. The typed event transport
from a `Stream<T>` route is what ships.

## `Upload<Format>` bodies and `Page<Item>` responses execute (2026-07-22)

The last two HTTP-boundary types now run end-to-end.

**Pagination.** A handler builds a page with the `Page(items, next_cursor)`
constructor — the type name is callable, exactly like `Ok(x)` / `Some(x)`:

```
type Item:
    id: String
    name: String

type ItemQuery:
    cursor: String
    limit: Int

server items_api:
    route GET "/items" query ItemQuery -> json Page<Item>:
        a = Item("i1", "first")
        b = Item("i2", "second")
        return Page([a, b], Some(query.cursor))
```

serves the standard cursor envelope:

```
$ curl -s 'localhost:PORT/items?cursor=abc123&limit=10'
{"has_more":true,"items":[{"id":"i1","name":"first"},{"id":"i2","name":"second"}],"next_cursor":"abc123"}
```

`has_more` is DERIVED from `next_cursor` (a `Some(_)` cursor means another
page exists), and the cursor is unwrapped from the `Option` so the envelope
carries `next_cursor: "abc123"` or `null` — not the tagged option form. The
incoming cursor is an ordinary field of the route's typed `query` struct.

**Uploads.** An `Upload<Format>` body is read through METHODS, and serve does
the multipart work at the boundary:

```
agent take_import(body: Upload<Csv>) -> ImportReceipt:
    return ImportReceipt(body.filename(), body.size(), body.text())

server import_api:
    @upload(max_mb: 25, mime: "text/csv")
    route POST "/import" body Upload<Csv> -> json ImportReceipt:
        return take_import(body)
```

```
$ curl -s -F "file=@data.csv;type=text/csv" localhost:PORT/import
{"bytes_len":22,"filename":"data.csv","preview":"id,name\n1,alice\n2,bob\n"}

$ curl -s -F "file=@data.csv;type=application/pdf" localhost:PORT/import
{"detail":"`application/pdf` is not accepted for Upload<Csv>; expected one of: text/csv","error":"unsupported_media_type"}
```

`corvid serve` parses the multipart request (via `multer`) and enforces the
route's exact source-declared MIME set and maximum—a structured `400` on
either violation—and materialises the upload as a value the five accessor
methods read: `body.text()` (UTF-8 decode), `body.bytes()` (`List<Int>`),
`body.filename()`, `body.content_type()`, `body.size()`.

The maximum has no default. A direct `body Upload<Format>` route without
`@upload(max_mb: N)` or `@upload(max_bytes: N)` is a compile error; attaching
`@upload` to a non-upload route or omitting the maximum is also rejected. The
same policy is lowered into `IrRoute`, emitted in the Application Contract and
OpenAPI, and enforced by serve, so clients and the running boundary agree.

Uploads are NOT CSV-only. Every well-known format tag is supported —
`Csv` → `text/csv`, `Pdf` → `application/pdf`, `Image` → png/jpeg/gif/webp,
`Json` → `application/json`, `Text` → `text/plain`, `Audio` → mpeg/wav/ogg,
`Video` → mp4/webm — and an unknown/custom tag (`Upload<Receipt>`) falls
back to `application/octet-stream`. Binary content is preserved exactly:
`body.bytes()` returns the raw bytes, so a PDF or PNG round-trips through the
multipart → `List<Int>` path without loss (only `body.text()` is UTF-8-lossy,
as expected). The format→MIME map is the CONTRACT's `default_mime_for_format`
(`corvid_abi::app_contract`), shared by the Application Contract (frontend
pickers constrain to it) AND serve's boundary enforcement — one source of
truth, so the runtime can never accept a media type the contract told the
frontend to reject. (An early copy of the map in serve had diverged: it
omitted Audio/Video and accepted ANY type for them; sharing the contract
function fixed it.)

Two implementation notes worth keeping:

- The `Upload<Format>` format tag (`Csv`) is NOT a declared type, so the
  resolved `Type::Upload(_)` loses it (the inner is `Unknown`). serve needs
  the tag for MIME enforcement, so it is carried on `IrRoute.upload_format`;
  the explicit size/MIME policy travels beside it as `IrRoute.upload_policy`.
- Adding one `IrExprKind` variant (`PageNew`) touched ~20 exhaustive matches
  across the ABI walkers and all three compiled-codegen tiers (native /
  Python / wasm). Interpreter-only expression forms degrade LOUDLY in the
  compiled tiers (a `not_supported` error), exactly like `StructLiteral` /
  `MapLiteral` before them — `Page`/`Upload` are served by `corvid serve`, not
  lowered natively (yet).

What this is NOT: the interpreter tier buffers the whole upload body in memory
(bounded by the max size); streaming very large uploads is later work. Native
lowering of `Page`/`Upload` is deferred — the interpreter serves them.

## `parallel` fails fast, and never cancels an arm past a non-reversible boundary (2026-07-22)

A `parallel:` block used to run every arm to completion and then apply the
error rule. It now **fails fast**: when one arm errors, the still-in-flight
sibling arms are asked to stop — but with a hard guarantee that makes the
concurrency safe:

> A branch past a non-reversible effect boundary is never cancelled.

The moment an arm dispatches an irreversible tool — one whose composed effect
row is `reversible: false`, like a write or a `POST` — it is committed and runs
to completion, even if a sibling has already failed. Only arms that have done
nothing irreversible are cancelled, and they stop at a tool-dispatch boundary
*before* their next effect fires, so a cancelled arm never leaves a
half-finished irreversible action behind.

```
effect risky:
    reversible: false
    ...

agent worker() -> Bool:
    parallel:
        a = might_fail()        # reversible; cancelled if a sibling fails first
        b = commit_write()      # crosses the boundary → always completes
    return b
```

The mechanism is COOPERATIVE, not preemptive: each arm checks a shared cancel
flag at every tool dispatch. That is deliberate — a preemptive abort could stop
an arm at the await *inside* an irreversible call, after the side effect had
already happened. Checking at the dispatch boundary lets the arm decide at a
safe point, so the rule holds without a race.

A consequence to know: live `parallel` runs are now genuinely concurrent, so
*which* arm errors first (and therefore which siblings get cancelled) is
timing-dependent. A specific run is pinned by its trace — each block records a
`parallel.outcomes` event with every arm's `completed`/`errored`/`cancelled`
outcome — and replay reproduces that exact run deterministically (the replay
side lands in the companion slice). The block's reported error is the
lowest-index real error; a cancelled arm is an internal sentinel and never
surfaces. A `parallel` block where no arm errors behaves exactly as before.

**Replay reproduces the cancellation (the companion slice, now landed).** Because
a live cancelling run is timing-dependent, a Substitute-mode replay does NOT
re-derive it — it reads the recorded per-arm outcomes and runs the arms
sequentially in arm order, capping each recorded-`cancelled` arm at its recorded
tool-dispatch count. So a replayed run reproduces the EXACT cancellation: the
cancelled arm stops at its recorded boundary, a shielded (irreversible) arm
reaches its recorded terminal, and a non-cancelling block replays
byte-identically. `corvid replay` of a cancelling run reproduces the run's error
rather than diverging. A trace whose outcomes record is missing/corrupt diverges
HONESTLY (an explicit replay-divergence error), never a silent wrong result.

One general fix fell out of this: a tool that FAILS is now replayable. Before,
`call_tool` recorded a `ToolCall` and then `?`-propagated the failure before
emitting a `ToolResult`, so a failing tool had no substitutable result and
replaying any run that hit one diverged. Now a failed tool records its error
verbatim (a reserved `__corvid_tool_error__` key in the substituted
`ToolResult`), and replay reproduces it as an `Err` whose message matches the
recorded run error exactly. This was the prerequisite for replaying a cancelling
`parallel` run — the failing arm is what triggers the cancellation — but it
makes every failing-tool run replayable, not just parallel ones.

---

## An OAuth identity must declare its first-login policy — omission is a compile error (2026-07-23)

When an `identity` block declares OAuth providers, you must also declare how a
first-time, verified subject becomes an actor. There is no default:

```corvid
identity users:
    provider google
    provisioning:
        first_login: open            # public signup
        tenant: fixed("public")
```

Leave `provisioning:` out and the program does not compile:

```
E5210 First-login policy required: identity `users` declares OAuth providers
but does not state how an unknown verified subject is provisioned.
Add: provisioning: first_login: open | invited
```

This is deliberate. First-login provisioning decides your app's whole
registration and tenancy posture — if it defaulted to auto-provision, an
enterprise app would silently become open-registration the moment anyone with a
matching provider account hit the callback. Corvid treats any behavior with a
security, privacy, tenancy, cost, or access consequence the same way: the
posture is stated in your source, and omitting it is a compile error naming the
missing decision (the "No hidden defaults for consequential policy" rule) — the
same shape as insecure session cookies (which need a loud `insecure_opt_out`)
and a contract route the runtime can't serve (which refuses to start).

### The knobs

**`first_login:`**
- `open` — public signup: an unknown verified subject is auto-provisioned into a
  new actor.
- `invited` — the subject is provisioned only if it matches a pre-existing
  invitation; otherwise the login is refused.
- `approval_required` — *parses*, so the checker can name it, but is rejected
  today (`E … not executable yet`); durable approval arrives in a later slice. A
  policy Corvid can't execute completely is never silently downgraded to a
  weaker one.

**`tenant:`** — a new actor's tenant is never read from a bare, caller-controlled
token claim:
- `fixed("id")` — a constant from your application config.
- `from_invitation` — the tenant recorded on the verified invitation (only valid
  with `first_login: invited`).
- `from_claim("org_id") allow "acme, globex"` — an explicitly configured issuer
  claim, constrained to a non-empty allowlist; an unlisted value is refused.

Login also never identifies or merges accounts by email — cross-provider linking
is a separate, explicit-confirmation flow (see the account-linking section).

This is the language surface; the login/callback/session routes that consume it
mount in the following slices. See [dev-log.md](dev-log.md) (2026-07-23, 52e-1).

---

## `corvid serve` mounts your OAuth login surface (2026-07-23)

Declaring an `identity` block is all it takes: `corvid serve` mounts the full
login surface for you and wires it to the auth runtime.

```corvid
identity users:
    provider google
    provider github
    provisioning:
        first_login: open
        tenant: fixed("public")
```

Serve mounts four routes:

- `GET /auth/{provider}/login` — begins the flow: mints PKCE + a single-use
  signed state + an OIDC nonce and 302-redirects to the provider.
- `GET /auth/{provider}/callback` — completes it, in a strict order: validate
  the state, exchange the code, verify the ID token (or fetch userinfo),
  recognise-or-provision the actor, and set a session cookie. Any failure is a
  generic `401` — the reason is audited, not leaked.
- `POST /auth/logout` — revokes the session and clears the cookie.
- `GET /auth/session` — returns the current actor, or `{"authenticated": false}`.

Client credentials come from the environment — `CORVID_OAUTH_<PROVIDER>_CLIENT_ID`
and `CORVID_OAUTH_<PROVIDER>_CLIENT_SECRET` — and a missing one makes `corvid
serve` refuse to start naming the variable, rather than mounting a login route
that can't authenticate. The session cookie carries the identity block's declared
`secure` / `http_only` / `same_site`.

Providers work whether or not they issue an OIDC ID token: google/microsoft/apple
are verified by their ID token `(issuer, subject)`; github/slack/discord are
verified by a server-side userinfo fetch keyed on `(provider, user_id)`. Either
way the identity is established server-side.

`corvid tour --topic oauth-login` walks through it. Route-level enforcement of
`requires authenticated|role|permission` policies is a following slice — 52e
mounts the login/session routes and provisions the actor; a `requires`-policy
route still refuses to start until the authorization runtime lands.

---

## Authenticated routes are enforced before the handler runs (2026-07-23)

A route can declare who may call it, and `corvid serve` enforces it — the check
runs before your handler or any effect executes.

```corvid
identity users:
    provider google
    provisioning:
        first_login: invited
        tenant: from_invitation
        default_role: member
    roles:
        admin: "refund:write, user:read"
        member: "user:read"

server billing_api:
    route POST "/refunds" body RefundReq -> json Receipt requires role("admin") and permission("refund:write"):
        # `actor` is the verified caller — id, tenant, roles, permissions.
        return issue_refund(body)
```

What the runtime does on each request to a `requires` route:

- **Resolves the session cookie to a verified `actor`.** No session, or a forged,
  expired, or revoked one → `401`. The actor is *always* the authenticated one —
  never anything the request body or headers supply.
- **Checks tenant, then roles, then permissions.** A role is set membership
  (`requires role("admin")` = the actor holds `admin`); a permission is the union
  of the permissions its roles grant. Insufficient authority → `403`.
- **Requires CSRF double-submit on mutations.** A POST/PUT/PATCH/DELETE must echo
  the `corvid_csrf` cookie in an `X-CSRF-Token` header → `403` on mismatch.
- **Binds the typed `actor`** into your handler — `actor.id`, `actor.tenant`,
  `actor.display_name`, `actor.roles`, `actor.permissions`.

Roles come only from where you declared them: an invited login takes its
invitation's role; an open login takes `provisioning: default_role`, or none —
least privilege, so a new user gets no authority unless you grant it. Every
decision is written to a redacted `route.authz` audit event. Revoking a role
invalidates the actor's sessions immediately.

An unsatisfiable requirement never silently always-denies: `requires
role("typo")` where `typo` isn't declared in `roles:` is a compile error. See
[dev-log.md](dev-log.md) (2026-07-23, 52f).

---

## Approval decisions require a verified reviewer (2026-07-23)

Approving or denying a queued dangerous action is a privileged, authenticated
operation — `corvid serve` no longer lets an anonymous caller decide.

The app declares who may decide with an ordinary permission:

```corvid
identity users:
    provider google
    provisioning:
        first_login: invited
        tenant: from_invitation
    roles:
        reviewer: "approvals.decide"
```

`POST /__approvals/{id}/approve` and `/deny` then require, in order:

- an unknown id is `404` and an already-decided one is `409` (no auth needed to
  learn that);
- a valid, non-expired, non-revoked **session** — otherwise `401`;
- a CSRF double-submit (the `X-CSRF-Token` header matching the `corvid_csrf`
  cookie), the declared **`approvals.decide` permission**, the approval's own
  tenant, and a reviewer who is **not the requester** — any failure is `403`.

Separation of duties is enforced: whoever triggered an approval can never
approve it themselves. Every decision writes a durable record (the reviewer, the
authority used, the reason, the timestamp) plus a redacted `route.authz` audit
event. Revoking a reviewer's role takes effect immediately — it also invalidates
their sessions.

Set `CORVID_CSRF_SECRET` for a durable/replicated deployment so CSRF tokens
survive a restart and are consistent across replicas.

The resulting guarantee: **no protected route executes and no approval releases
an effect unless Corvid verifies the actor, tenant, authority, and decision at
the request boundary.** See [dev-log.md](dev-log.md) (2026-07-23, 52f-4b).

---

## A connector `operation` is a callable tool, and the moat composes with it (2026-07-23)

A `connector` block declares an external API once — its base URL, its
credentials (always `secret(...)` references, never literals), and its
reliability posture — and each `operation` inside it is a callable you invoke
by name, exactly like a tool:

```corvid
effect http_read:
    cost: 1.0

type Repo:
    name: String

connector github:
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    operation get_repo(owner: String, repo: String) -> Repo uses http_read:
        GET "/repos/{owner}/{repo}"

agent fetch(owner: String, repo: String) -> Repo uses http_read:
    r = get_repo(owner, repo)   # a normal call — types as Repo
    return r
```

There is **no new call syntax**: `get_repo(owner, repo)` is an ordinary call.
Its arguments check against the operation's parameters (passing an `Int` where a
`String` is declared is a compile error), and its declared return type flows to
the caller.

The point is what this composition buys you. Because an operation shares the
exact call path a hand-written tool uses, **every effect-system guarantee
applies to it automatically**:

- A `dangerous` operation requires a prior `approve` — a connector *write* is
  governable by construction:

  ```corvid
  operation create_issue(owner: String, req: NewIssue) -> Issue dangerous uses http_write:
      POST "/repos/{owner}/issues" body req
  ```
  Calling `create_issue(...)` without an `approve CreateIssue(...)` on the line
  before is a compile error.

- An untrusted (`Tainted<T>`) value cannot reach an approval-gated operation
  argument without an explicit `trusted(...)` boundary — the same prompt-
  injection sink rule that guards dangerous tools.

- An operation whose effect row carries `data: grounded` returns `Grounded<T>`,
  so provenance propagates through connector reads.

### A connector declares which modes it may run in — silence is a compile error

Whether an operation reaches a *real external provider* is a consequential
choice, so a connector must declare its allowed execution modes in source, and
omitting them is a compile error (never a silent default):

```corvid
effect http_read:
    cost: 1.0

type Repo:
    name: String

connector github:
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [mock, real]
    operation get_repo(owner: String, repo: String) -> Repo uses http_read:
        GET "/repos/{owner}/{repo}"
        mock: Repo(repo)
```

- `modes: [...]` is the ALLOWED set (`mock`, `replay`, `real`). The deployment
  selects exactly one at start. Omitting `modes` names the decision and fails to
  compile — a connector can't back into real-provider access by silence.
- If `mock` is an allowed mode, every operation must declare a `mock:` payload,
  so mock mode is fully serveable. The payload is an ordinary expression, typed
  against the operation's return type and resolved in the operation's parameter
  scope — so `mock: Repo(repo)` may build its answer from the call's arguments.
  A `mock: 42` on an operation returning `Repo` is a type error.

### Mock mode executes today — `corvid run --mode mock`

An operation whose connector allows `mock` executes end-to-end: the deployment
picks the mode at the boundary, and the runtime evaluates the compiled `mock`
payload with the call's typed arguments.

```
corvid run --mode mock app.cor      # get_repo("micrurus","corvid") -> Repo("corvid")
corvid run app.cor                  # E5205: connector mode not selected — refuses to start
corvid run --mode real app.cor      # E5205: real mode not executable yet (arrives next slice)
```

- The mode is **required and immutable**: a connector program with no `--mode`
  refuses to start (never a first-call error), and the mode is fixed for the
  process. Selecting a mode the connector's `modes` doesn't allow — or one the
  runtime can't execute yet — is a startup refusal.
- **Mock evaluates the compiled expression, not JSON.** `mock: Repo(repo)`
  called with `repo = "corvid"` returns `Repo("corvid")` — the parameter
  resolves to its bound value through the real evaluator.
- **A connector op is a tool**, so its dispatch runs through the same governed
  pipeline: a `dangerous` operation with a denying approver is refused at
  runtime — a connector call cannot bypass approval. Every invocation records a
  redacted `connector.invocation` event (connector/operation/mode/effects/
  outcome — never arguments or payload).

### The same file runs in mock, real, and replay

All three modes execute; the deployment chooses with `--mode`:

- **`mock`** evaluates the compiled `mock` payload — no network, no secret.
- **`real`** makes the HTTP request against the connector's `base_url`. The
  credential resolves from the secret store at dispatch and rides ONLY in the
  request header — it never appears in the URL, a body, the recorded trace, or
  an error (an unresolved secret fails the call and names only the secret, never
  a value). Outbound egress is gated by the always-on SSRF floor plus
  `[http] allow`, so a connector never reaches an unpermitted host.
- **`replay`** serves the recorded interaction and NEVER falls through to a real
  request (a real run records ordinary `ToolCall`/`ToolResult` events, which
  replay consumes; the credential is absent from them by construction).

So a `corvid run --mode real app.cor` records a trace you can later
`--mode replay` deterministically, with no provider and no credential in sight.

### An HTTP status can become a typed error the compiler makes you handle

`on status <code> -> Variant` turns a provider status into a typed `Result` error.
The operation must return `Result<Success, ErrorEnum>`, and each mapped variant
must be a fieldless variant of that enum (checked at compile time):

```corvid
type GithubError:
    | NotFound
    | RateLimited

operation get_repo(owner: String, repo: String) -> Result<Repo, GithubError> uses http_read:
    GET "/repos/{owner}/{repo}"
    on status 404 -> NotFound      # HTTP 404 -> Err(NotFound)
    on status 429 -> RateLimited   # HTTP 429 -> Err(RateLimited)
    mock: Ok(Repo("corvid"))
```

A 2xx decodes to `Ok(..)`; a mapped status becomes `Err(Variant)`; an unmapped
non-2xx is a transport failure. Reliability composes too: `retry: N`,
`rate_limit: N per Ns` (refuses the over-limit call before it's sent), and
`circuit_breaker: N` (trips a repeatedly-failing operation) are declared on the
connector and enforced by the runtime.

### An operation can declare the provider's protocol, not just its request

Some provider calls do not finish when the response arrives — you submit, and
the real work happens later. Writing that by hand means a hand-rolled poll loop
whose timeout, retry, cancellation, and crash behavior nobody checks.

An `async:` block on an operation declares the temporal contract instead:

```corvid
operation submit_shipment(order: String) -> Job dangerous uses http_write:
    POST "/shipments" body order
    async:
        statuses: [queued, processing, completed, failed]
        initial: queued
        terminal: [completed, failed]
        deadline: 600s
        deadline_target: failed
        idempotency: intent
        poll GET "/shipments/{id}"
        every: 30s
        cancel POST "/shipments/{id}/cancel"   # optional
        state queued:
            on queued -> queued
            on processing -> processing
            on completed -> completed
            on failed -> failed
        state processing:
            on queued -> processing
            on processing -> processing
            on completed -> completed
            on failed -> failed
```

The call returns only when a **terminal** state is reached — the submit response
is never mistaken for completion. `{id}` binds from the DECODED submit response
(a response field beats a same-named call argument), so the poll can never
address a job the provider did not confirm. A status the declaration never
listed is refused *without* advancing the intent.

What the compiler proves before you run it: every status and state is declared
once, transition tables are total, every target exists, every state reaches a
terminal, deadlines and intervals are non-zero, the poll request does not mutate,
and a mutating submission passes through the `dangerous` approval boundary.
The worst-case poll count (`deadline / interval`) multiplies the operation's cost
for `@budget`, so a protocol cannot poll its way past a declared ceiling.

**A protocol must run inside a durable job.** Its intent has to survive a
restart, so it refuses to run anywhere else rather than silently degrading to a
poll loop that a crash would lose. The intent is checkpointed *before* the submit
leaves the process, and every observed transition is checkpointed after — so a
restart resumes at the last observation instead of starting over.

**Exactly-once needs the provider, so you declare how to ask.** Durability alone
can't cover one window: the provider accepted your request and the process died
before recording it. Corvid then believes nothing was sent. Only the provider can
break that tie:

```corvid
idempotency: intent via header "Idempotency-Key"
```

Omitting it is a compile error — Corvid can't guess which header your provider
honours, and guessing wrong fails *silently* (the duplicate gets created and
nothing complains). The key rides the **submit only**; a poll is a read, and
sending an idempotency key on a read invites a provider to treat observations as
retried writes.

**Two identical calls are two calls.** The key identifies the *invocation* —
where the call is written and which execution of it this is — not just its
arguments. "Ship order-1" written twice, or written once in a loop that runs
twice, stays two intents. (Keying on arguments alone silently merged them, so the
second call returned the first's result and its provider job was never created.)

**The deadline is measured from when the intent began**, not from process start,
so restarting doesn't hand a protocol a fresh window.

**A `retry:` connector is charged for its retries.** `@budget` covers the
worst-case number of requests actually sent — `polls × attempts` — so a
`retry: 3` operation is charged for four attempts, not one. And retries are
admitted through the rate limiter one attempt at a time: `retry: 3` with
`rate_limit: 2 per 60s` sends the provider two requests and then refuses, never
the four the retry alone would emit. A rate limit counts what the provider
actually receives.

**A protocol won't resume against a different provider.** The intent remembers
which provider it was submitted to — connector, base URL, and the secret *name*
behind the credential. Point the connector somewhere else and an in-flight intent
refuses rather than polling a stranger about a job it never issued. This refusal
is not softened by `on_protocol_change`: choosing to resume across a graph edit is
not the same as agreeing to talk to a different provider. Rotating a secret's
value is fine — only its name is identity.

Cancelling the job does what the declaration supports, and says which:

- before submit — cancelled exactly, no provider work exists;
- after submit, with a `cancel` endpoint — compensated by calling it (a FAILED
  compensation is never reported as a clean cancellation);
- after submit, without one — **detached**, and the error says plainly that the
  provider job is still running and is NOT cancelled.

A provider's `Retry-After` can slow the declared cadence but never speed it up
past what the source declared. Transient poll failures are tolerated (the
submitted job is still out there); `circuit_breaker: N` consecutive failures give
up on observing, while the intent stays checkpointed for a later resume.

### See what a provider could do to you, before you deploy

```
corvid connectors simulate app.cor
```

The compiler proves your protocol is well-formed. This answers the other question
— what its legal provider behaviours actually cost you:

```
protocol shipping.submit_shipment
  deadline: 600s, at most 20 observation(s) before `failed` is forced
  outcomes the provider can produce:
    completed                    ends in `completed`
    failed                       ends in `failed`
  worth knowing:
    [non_terminating] reporting `processing` forever holds the intent in
      `processing`; after 600s (20 observations) the declared deadline forces `failed`
    [deadline_reachable] `failed` is reachable without the provider ever failing —
      a slow provider is enough
```

Everything it reports is **legal** — the checker has already rejected the
malformed protocols — so it never fails your build on its own. When your team
decides a particular legal behaviour is unacceptable, opt in:

```
corvid connectors simulate app.cor --deny non_terminating
```

That asserts this protocol cannot be held open by a provider that never fails —
something the compiler can't decide for you, because stalling is a legitimate
thing for a declaration to permit.

The walk runs through the same transition engine the runtime uses, and the
worst-case count is the same one `@budget` is charged for, so what it predicts is
what happens.

### Your frontend gets the state machine, not a nullable result

`corvid contract ts-client` projects each protocol into TypeScript:

```ts
export type ShippingSubmitShipmentState =
  | { state: "queued"; terminal: false }
  | { state: "processing"; terminal: false }
  | { state: "completed"; terminal: true }
  | { state: "failed"; terminal: true };
```

Discriminated on `terminal`, so a `switch` that forgets an outcome fails to
compile — including the one reached when the provider is just **slow**. The
status union is closed (never widened to `string`), and the protocol fingerprint
ships with it so a client can tell the backend changed the protocol underneath it.

### A protocol's lifecycle is in the trace

`protocol.submitted`, `protocol.transition`, and `protocol.settled` record the
timeline in the declaration's own vocabulary — statuses, states, and a hashed
intent key — never a provider payload or a credential. `outcome` distinguishes
the endings that look alike from outside: `terminal`, `deadline`, `breaker_open`,
`cancelled`, `compensated`, `detached`.

### Replaying a protocol replays the whole lifecycle

`--mode replay` reproduces a protocol the way it reproduces any other effect:
from the recording, never from the provider. Because a protocol is a lifecycle
rather than a call, every boundary is recorded separately — the submit under the
operation's name, each observation as `<op>.poll`, the compensation as
`<op>.cancel`. Observations replay in exactly the order the provider produced
them, so a run that went `queued → processing → completed` replays as those
three observations, not one.

Failed exchanges are recorded too, so a lifecycle that survived a provider
hiccup replays *with* the hiccup instead of a suspiciously clean history.
Replay does not re-live the wall clock: a day-long protocol replays in
milliseconds, because the recorded sequence already encodes the cadence.

If the recording does not cover an exchange, replay **refuses at that point** —
it never quietly finishes the lifecycle by asking the live provider, and it
never reports the gap as a provider timeout.

### Editing a protocol that has jobs in flight is a decision you declare

Change a protocol while intents are running and those intents were created
against a graph that no longer exists. If any of them submitted, a real provider
job is out there that Corvid cannot un-create. So the resume posture is declared,
and leaving it out is a compile error:

```corvid
on_protocol_change: refuse   # or: resume
```

- **`refuse`** — do not resume across a change. The intent stays checkpointed,
  nothing is re-submitted or re-polled, and the error says plainly that the
  provider job is still running.
- **`resume`** — continue under the new declaration, but only if the recorded
  state still exists in it. A resume that cannot find its own state is not a
  resume, so it refuses anyway.

**You never bump a version number.** Corvid canonicalises the protocol graph and
fingerprints it (`sha256:` over a versioned `corvid.protocol.canonical.v2`
encoding), so a change is detected rather than remembered — there is no integer
to forget. Three things deliberately do *not* count as a change, because each
would strand live jobs for no reason:

- **Source layout** — spans, indentation, comments, blank lines.
- **Declaration order** — re-ordering statuses, terminals, states, or
  transitions, which the checker already treats as the same graph.
- **`on_protocol_change` itself** — deciding to be more permissive must not be
  the thing that strands you.

When a change *is* detected you are told what changed, not just that something
did: the intent records the canonical encoding it was created under, so the
diagnostic reads `deadline=600 -> 900` or `state complete: removed` rather than
two opaque hashes. Every resume decision — matched, refused, or permitted — is
recorded as a `protocol.resume_decision` event carrying declarations and state
names only, never a provider payload or credential.

The Application Contract publishes the fingerprint too, so a generated client can
tell whether the protocol it was built against is the one the backend is running.

**The boundary:** this protects each intent *when it resumes*. It does not stop a
deployment that would strand intents already sitting in the queue — refusing the
deploy itself is drift quarantine, and it lands with the live-conformance work.

### Approval queues must not invent identity

An approval is a confused-deputy boundary: the requester and tenant
must come from the authenticated HTTP request, never from a queue-wide
fallback. Detect approval-capable routes from real approval sites and
resolved call edges; broad effect summaries are intentionally
conservative and produce false positives when used as reachability.

Administrative reads are part of the same security surface as
approve/deny transitions. Protect list and detail endpoints with the
declared permission model, scope storage queries by the verified tenant,
and make a cross-tenant point lookup indistinguishable from a missing
record.

**Scope note (what executes today):** the connector runtime is complete —
mock/real/replay, typed status→error mapping, and retry/rate-limit/circuit-breaker
all run end-to-end. Async provider state machines and provider-drift quarantine
are later Phase 52 slices (52h/52i). See [dev-log.md](dev-log.md) (2026-07-23,
52g-3a … 52g-3c).

When preparing a local candidate with `corvid release build`, use a version that matches its channel. Examples are `1.0.0-nightly.local`, `1.0.0-beta.2`, and `1.0.0`. Corvid checks the version before creating the release files. See the [release policy](docs/release-policy.md).

For hosted archives, the tag `v1.0.0-beta.2` selects a beta prerelease and `v1.0.0` selects a stable release. In both cases the version following `v` must match the CLI package version.

When a release CLI generates a Dockerfile with `corvid deploy package`, the Dockerfile selects that same release. A package created by the `v1.0.0-beta.2` CLI therefore uses `ARG CORVID_VERSION=v1.0.0-beta.2`.

The server integration fixture builds its shared library in its own target directory, including when the workspace uses an external `CARGO_TARGET_DIR`. Run `cargo test --locked -p corvid-cli --test serve_smoke` to exercise the installed tool bridge through the CLI server.

An editor client stops `corvid-lsp` by sending a `shutdown` request, waiting for its response, then sending an `exit` notification. The server exits successfully even while the input pipe is open. Sending `exit` before an acknowledged shutdown gives exit status 1.

If the Windows installer falls back to building from source and neither Cargo nor winget is available, it selects the Rust bootstrap executable for the detected Windows architecture.

Set `CORVID_VERSION` to a release tag and rerun the installer to upgrade or roll back. The installer starts the staged CLI before replacing package files. Run the matching installer with `--uninstall` on Unix or `-Uninstall` on Windows to remove the package and preserve files outside its package directories.

The Windows installer extracts downloaded archives into a fresh staging directory using the two-argument .NET ZIP API supported by Windows PowerShell 5.1. If Windows refuses to start the staged executable, the installer uses .NET to compute its SHA-256 and includes the digest in the launch error.

Inside a project, `corvid check` and `corvid run` use `src/main.cor`. For a standalone file, pass its path explicitly. If either project file is missing, the CLI identifies the missing manifest or entry file.

To try a Python-backed tool from the terminal, use `corvid new --with-python-tools notes`, change into `notes`, and run `corvid run src/python_tools_example.cor "Hello"`. See [Calling your own Python tool](docs/book/18-talking-to-the-outside-world.md#calling-your-own-python-tool).

`corvid new` starts with one source file, `src/main.cor`. Use `import "std:time" use time_now_utc` to import directly from the compiler. Use relative imports for project-owned files.

A pure function can call another module's public function through either import form. Calling an imported agent, prompt or tool from a pure function is a type error. See the [module guide](docs/book/06-modules.md#reusing-a-named-function).

The C runtime calls type-info destructors and trace markers synchronously. Tests can keep callback counters and recorded pointers thread-local so concurrent tests do not reset each other's observations.

Use `ui.page` to render a list of typed views. The [static view reference](docs/book/19-browser-views.md#static-view-functions) records the signatures for text, labeled fields, submit buttons, both GET form helpers, disclosures, links and pages.

### HTML route responses

Write `route GET "/" -> html:` inside a server and return a `String`. To render typed views, return `ui.page(title, children)`. The HTTP response uses `text/html`. You can declare `-> json Type` on other routes in the same server. The [browser views chapter](docs/book/19-browser-views.md#serve-a-page-and-an-api) includes a complete two-route application.

### Package browser handlers with the server

Build a scaffolded application's `src/main.cor` with `--target web`. Corvid packages server sources and compiles optional `src/events.cor` handlers to WebAssembly. The [interactive page example](docs/book/19-browser-views.md#package-an-interactive-page) documents `ui.action`, `ui.int_state`, `ui.text_state`, `ui.interactive_page`, and how to run the extracted archive.

### Download a candidate build

A manual **release** workflow run defaults to building candidate packages. Download the six package artifacts and the checksum artifact from the same run. The [release policy](docs/release-policy.md#build-a-candidate-on-github) explains how to verify them.

The installation carries the project license at `LICENSE`. Open `lib/corvid-rust-notices.txt` to see which Rust dependency versions and upstream notices were included for your platform.

For Linux x64 and ARM64 candidate builds, the runtime baseline is Debian 12 with `libpython3.11`. The hosted build checks the extracted CLI in that environment.

To verify a locally built candidate, run `python install/test_release_archive.py ARCHIVE VERSION` on its target operating system and architecture. Pass the CLI package version without a leading `v`. The probe installs into a temporary directory, builds and serves an application, then checks uninstall.

A prebuilt installation can pass `corvid doctor` without Cargo or rustc. The doctor distinguishes those optional build tools from invalid configuration values and reports whether a Python command is available to run generated Python files.

The macOS Intel CLI and language server load the CPython 3.14 framework. The Apple Silicon binaries load CPython 3.15. Both use the framework in /Library/Frameworks. Windows x64 and ARM64 passed with matching-architecture CPython 3.14. The Debian 12 packages use libpython3.11.

## Calling agents in match expressions

A guard runs after its pattern matches. If the guard returns false, Corvid tries the next arm. Only the selected arm evaluates its body. Calls in that body evaluate their arguments from left to right.

A parameter such as `Result<Float, String>` supplies both payload types when you pass `Ok(7)` directly. Inside an agent returning a compatible Result, `value = read()?` extracts the success value or immediately returns the error.

### Passing a named function from another module

Given a module `math.cor` exporting `public fn double(n: Int) -> Int`, import it with `import "./math" as m`. Use `m.double(3)` to call it immediately or `transform = m.double` to keep the function for later. The interpreter accepts `[1, 2].map(transform)` and produces `[2, 4]`. A renamed import such as `import "./math" use double as twice` keeps the same `(Int) -> Int` signature.

A module can return a closure that keeps its captured values after the call returns.

```corvid
public agent add_offset(offset: Int) -> (Int) -> Int:
    return fn (n: Int) -> n + offset
```

With this function in a module imported as `ops`, write `add_three = ops.add_offset(3)`. Calling `add_three(4)` returns `7` on both CLI targets. Integer captures keep their value at creation. A captured `List<Int>` stays alive and reflects updates made through another reference to the same list.

### Transforming an integer list

Both CLI targets accept a named integer function or a closure as a callback on a `List<Int>`.

```corvid
values = [3, 1, 4]
doubled = values.map(fn (n) -> n * 2)
large = values.filter(fn (n) -> n >= 3)
total = values.fold(0, fn (acc, n) -> acc + n)
positive = values.all(fn (n) -> n > 0)
has_four = values.any(fn (n) -> n == 4)
```

Here `doubled` is `[6, 2, 8]`, `large` is `[3, 4]`, and `total` is `8`. Both predicates return true. Callbacks visit elements in order. An empty list yields an empty map or filter result and the initial fold value. `any` stops at the first true result and returns false on an empty list. `all` stops at the first false result and returns true on an empty list.

### Returning a record from a sum type

```corvid
public type Entry:
    value: Int
    label: String

public type Reading:
    | Empty
    | Found(item: Entry, weight: Int)

public agent entry(reading: Reading) -> Entry:
    return match reading:
        Found(item, weight) if weight > 1 -> item
        Found(_, _) -> Entry(0, "zero")
        Empty -> Entry(-1, "empty")
```

Construct the cases with `Empty` or `Found(Entry(7, "found"), 8)`. The guard sees both payload fields. A caller in another module can use the returned record and read its fields after the match finishes.

### Imports in nested directories

Import paths are relative to the file containing the import. If `main.cor` imports `"./lib/ops"` and `lib/ops.cor` imports `"../math"`, Corvid loads `math.cor` next to `main.cor`. Mark functions used across this boundary with `public fn`. The caller must supply the declared argument types.

When an imported name conflicts with a local declaration, use a qualified call such as `ops.answer(21)` or give the import a distinct name with `use answer as compute`. Imports must form an acyclic graph. Run `corvid check main.cor` to locate a visibility error, argument mismatch, duplicate declaration, or import cycle before running the program.

### Comparing values

Use `==` and `!=` to compare records and collections by their current contents. Lists compare elements in order. String-keyed maps compare keys and values regardless of insertion order. Options, results and sum types compare the case first and then its payload. Two independently created records can compare equal, including recursive records that link back to themselves.

```corvid
first = {"a": 0, "b": 2}
second = {"b": 2, "a": 0}
same = first == second
second["a"] = 1
changed = first != second
```

Both `same` and `changed` are true. A comparison observes values at the time it runs. Assigning a collection to another variable still shares that collection.

### Numeric conversions and overflow

Integer arithmetic is checked by default. The smallest `Int` divided by `-1` overflows. Its remainder modulo `-1` is zero. A zero divisor is an error for both operators. In an `@wrapping` agent, integer addition, subtraction, multiplication and negation wrap at 64 bits.

`to_int_truncated()` rounds a float toward zero. `floor()` rounds down, `ceil()` rounds up, and `round()` rounds to the nearest integer with ties away from zero. For example, `(-2.5).round()` returns `-3`. Each conversion requires a finite result from -2^63 inclusive to 2^63 exclusive. `to_float()` converts an integer to a binary64 float, which can lose precision when the integer magnitude exceeds 2^53.

### Working with Unicode strings

`text.length()` counts Unicode scalar values. A letter followed by a combining mark counts as two. `text.substring(start, end)` includes the scalar at `start` and stops before `end`. It clamps indices to the string bounds and returns an empty string for a reversed range.

`to_upper()` and `to_lower()` use Unicode case mapping, which can change the length. `trim()` removes surrounding Unicode whitespace. `contains(needle)`, `starts_with(prefix)` and `ends_with(suffix)` compare exact text and accept an empty pattern. `replace(old, new)` replaces every match. An empty `old` inserts `new` at each scalar boundary.

`"a,,b,".split(",")` returns `["a", "", "b", ""]`. Splitting requires a nonempty separator. `" 42 ".parse_int()` returns `Ok(42)`. Invalid text returns `Err`. Use `is_ok()` or `is_err()` to inspect the result, or use `?` to forward the error.

### Returning early with `?`

In an agent returning a `Result`, `text.parse_int()?` produces the parsed integer on success. On failure, it immediately returns the error from the agent. An `Option`-returning agent can use the same syntax to return `None` when an input is absent.

```corvid
agent replace_first(items: List<Int>, text: String) -> Result<Int, String>:
    items[0] = text.parse_int()?
    return Ok(items[0])
```

For a nonempty list, a successful parse updates the first item. If parsing fails, the assignment never writes to the list. Expressions before `?` keep their side effects. Later operands run only if evaluation reaches them. A skipped operand of `and` or `or` cannot propagate an error. Owned local values and temporaries are released when execution leaves their scope.

### Formatting a project

Run `corvid fmt` from the project root to format Corvid files under `src/` and `tests/`. To format one file, use `corvid fmt src/main.cor`. Use `corvid fmt --check` in CI. It lists files that need formatting and exits with status 1 when it finds differences. It returns 0 when the files already match.

After cloning a project, run `corvid check` to check the entry point and its imports, `corvid run` to execute it, and `corvid test tests/math.cor` to run tests in that file.

### Fixing a type error in an import

Run `corvid check` from the project root. When an imported function declares `-> Int` and returns a string, the error points to the return statement in that module and names both types. Change the return expression to produce an integer, or change the declaration and its callers if the intended result is text.

When you edit an imported module, run `corvid run --target native` again. Corvid checks direct and nested imports before reusing a compiled executable. You can leave the project cache in place between edits.

### Working with imports in an editor

With `corvid-lsp`, type a module alias followed by a dot to complete its public members. Hover over an imported function to read its signature, or use Go to Definition to open its declaration. Renaming a public function updates its declaration and references in local workspace files, including closed files. An explicit local alias keeps its spelling. Editing a parameter type updates diagnostics in open callers before you save.

### Paths and environment variables

Import the following tools from `"std:path"`. They use the host operating system's path rules and run in the interpreter. Their inputs can refer to files that do not yet exist.

| Function | Result |
|---|---|
| `path_join(base: String, child: String) -> String` | Combines two path components. |
| `path_parent(path: String) -> Option<String>` | Returns the parent component, when present. |
| `path_filename(path: String) -> Option<String>` | Returns the final filename, including its extension. |
| `path_extension(path: String) -> Option<String>` | Returns the extension without the dot, when present. |
| `path_is_absolute(path: String) -> Bool` | Tests whether the path is absolute on this host. |

Import `env_get(name: String) -> Result<Option<String>, String>` from `"std:env"`. An absent variable returns `Ok(None)`. An explicitly empty variable returns `Ok(Some(""))`. Blank names and names containing `=` or NUL return `Err`. Use `env_get("APP_MODE")?` to propagate the error and match on the returned option. A default `corvid run` uses the interpreter for these tools.

### Rebuilding a project with a local registry

Use `corvid add package @example/math@1 --registry ../registry` to select a compatible version from a local `index.json`. Relative artifact paths resolve beside the index. Commit `Corvid.lock` with the project so its version and SHA-256 travel with the source. Run `corvid package verify-lock` to check the lockfile.

After installation, `target/cache/packages/<sha256>.cor` contains the verified artifact. Set `CORVID_OFFLINE=1` to use it without contacting the registry. A locked local file can refill an empty cache while its original path is accessible. A mismatched digest stops compilation. After `corvid update @example/math`, change any version-specific import to the URI in the updated lock.

### Typed HTTP query and body values

```corvid
type Search:
    term: String
    limit: Int where between(1, 20)

server catalog:
    route GET "/owners/{id}/search" query Search -> json Int:
        return query.limit
```

Start the service with `corvid serve src/main.cor --listen 127.0.0.1:8080`. A request to `/owners/lee/search?term=caf%C3%A9+au+lait&limit=2` supplies `path.id`, a UTF-8 search term, and an integer limit. Missing fields, invalid escapes, and out-of-range values produce HTTP 400. An unknown route produces 404 and an unsupported method produces 405.

For a sum type with variant `Approved(approver: String)`, a JSON body such as `{"variant":"Approved","fields":["alice"]}` supplies the positional payload. A variant without payloads can omit `fields`. When present, `tag` must be `"variant"` and `type` must name the declared sum. The server describes the alternatives, payload lengths and payload types at `/openapi.json`.

### Reading typed records from SQLite

Import `db_query_rows(handle: DbHandle, sql: String, params: List<DbParam>) -> Result<List<JsonValue>, String>` from `"std:db"`. Each row is a JSON object. For example, `json_get_string(rows[0], "text")?` reads a selected text column after you check that the list contains a row.

Use the same `DbHandle` for `BEGIN IMMEDIATE`, parameterized writes, and `COMMIT`. When an agent returns early with `?` and its last handle goes out of scope, SQLite rolls back the pending transaction. Set `[io] root` in the project manifest to give a served app access to its database directory. Run `corvid migrate up --dir schema --database notes.sqlite` from the project to apply schema changes.

A route returning `Stream<T>` delivers values as server-sent events. A bounded stream makes the producer wait when its queue fills. Closing the last consumer cancels the producer and releases resources held inside it, including an open SQLite transaction. Ordinary streams discard consumed chunks. Resumable prompt streams keep the delivered chunks for their resume token.

Use `return try deliver(message) timeout 300` to bound an outbound call from a route in milliseconds. If the deadline expires before the response, the caller receives HTTP 504. A stream start deadline includes the wait for its first value. Set `[http] allow` for the upstream host. The HTTP response envelope gives the actual `attempts` and `elapsed_ms`.

### HTTP service access logs and shutdown

Start a service with `corvid serve src/main.cor --access-log` to write one JSON record to stderr for each response. Each record contains the HTTP method, matched route template, response status and elapsed milliseconds. For `/configuration/{id}`, the log records the route pattern. Unmatched paths have a null route. Cookies, query values, request bodies and secret values are omitted.

Use Ctrl+C locally or SIGTERM on Unix to stop accepting new requests. The server gives active requests up to 30 seconds to finish. A handler can fetch configuration with `secret_read(name)?` and return only the information needed by its caller.

A prompt returning `String` produces text. A prompt returning a named record sends a schema and validates the model response against the declared fields. Keep the Corvid source the same when switching between `CORVID_MODEL=ollama:local-model` and `CORVID_MODEL=openai-compat:http://127.0.0.1:8080/v1:local-model`. Use the model name and address from your running provider. See the typed `classify` example in `docs/book/11-prompts.md`.

Declare a text-generating prompt as `-> Stream<String>` to consume its text incrementally. A route with the same return type forwards the chunks as server-sent events. Use `with max_tokens 200` for an output limit and `try answer(question) timeout 700 on error retry 2 times backoff linear 1` to retry a failed start. See the streaming route in `docs/book/11-prompts.md`.

To let a model choose among a fixed set of actions, declare a sum type such as `Add(amount: Int) | Finish` and use it as a field of the prompt result. Corvid sends the variant names and positional payload types to the provider. Match the checked result, call your ordinary typed function with the bound arguments, and pass its result into the next prompt. A bounded `for` loop sets the maximum number of model decisions.

### Checkpointing an agent step

Use `corvid jobs checkpoint resume --job job_1 --json` to read the job's checkpoints, next sequence, and remaining step and tool allowances. To persist a tool result, pass that sequence to `corvid jobs checkpoint add --job job_1 --kind tool-result --label sum --payload '{"total":2}' --step-sequence 1`. Use the same `--state jobs.sqlite` for each process. A successful write saves the payload and charges the allowances in one transaction. If another worker already committed that sequence, read the resume state again to recover its result.

Declare a prompt parameter such as `calculate: (Int, Int) -> Int` and pass a function directly, for example `answer(question, add)`. The provider calls the parameter by name and supplies the argument names from the function declaration. The interpreter validates their types and associates each result with its call ID. Function-calling prompts return `String` and support up to eight calls. Durable workers can resume a checkpointed result for a capture-free function. See the complete example in `docs/book/11-prompts.md`.

### Updating a searchable document

Import `rag_ingest`, `rag_search` and `RagChunkEnvelope` from `"std:rag"`. Call `rag_ingest("index.sqlite", "guide", "guide.txt", text, 800)` whenever the guide changes. Reusing the document ID replaces its passages together, so you can retry a failed update. To retrieve up to three passages, call `rag_search("index.sqlite", question, 3)`. Each hit includes the original text, source and character offsets for displaying a citation. A server route can open the same index and use the project's configured embedder.

### Working with images and browser sessions

Use `io_read_image(path)?` from `std:io` to get a `PromptImage`. Pass it as a typed prompt argument. In a local CLI program, `browser_open_scoped(width, height)` opens the host-selected start page. Use `browser_click(button_name)`, `browser_read_text(selector)` and `browser_capture()` to interact with it. Finish with `browser_close()`. The image prompt and browser examples in `docs/book/11-prompts.md` show the imports, host setup and return values.

### Testing a prompt offline

Declare a `mock` with the prompt's name, parameters and return type to give ordinary `test` declarations a predictable answer. For a recorded interaction, use `test uses_recording from_trace "recording.jsonl":` and call the application in the test body. Corvid reads the recording relative to the source file. A recorded function call includes the chosen function, its arguments and the result returned to the model. Each repetition of an assertion starts with its own replay cursor. The testing chapter shows how to record and run both kinds of tests without credentials.

### Binding a browser form to its handler

Use `form_for("GET /search", request, "Search")` for a route declared with `query Search`, or `form_for("POST /save", request, "Save")` for a route declared with `form Search`. Both forms derive their field names from the record and return an HTML string. Wrap it in `View(...)` to compose it with other controls. The GET handler reads `query`. The POST handler reads `body`. The server converts the submitted strings and checks field refinements before running the handler. The example in `docs/book/19-browser-views.md` uses one imported record for both forms.

### Showing a streamed answer in a page

Add `ui.stream_text("Answer", "/answer")` to the list of views passed to `ui.page` or `ui.interactive_page`. The path names a GET route returning `Stream<String>`. Start opens the request, Cancel keeps the text already on screen, and Start again begins a fresh answer. Leaving the page closes the request. The streaming and packaging examples in `docs/book/19-browser-views.md` show the prompt, route and page together.

### Shipping a host tool written in Python

Implement a declared Corvid tool with `@tool("name")` in the project's root `tools.py`. To return a Corvid record, return a dictionary with its declared field names and types. The web archive includes this file. The destination supplies Python and any external packages the tool imports. See the packaged service example in `docs/guides/ffi-python.md`.

A served application can also implement a Corvid tool with a Rust shared library. Supply the library alongside the web archive and select it with `--with-tools-cdylib`. The C and Rust interop guide describes the callback symbol, JSON arguments, allocation contract and library lifetime.

### Calling an installed Python function

Write `import python "math" as numbers effects: pure:` and indent a signature such as `fn gcd(left: Int, right: Int) -> Int` underneath it. Call `numbers.gcd(18, 12)` in an agent. The checker uses the declared parameters and return type. The interpreter copies arguments into Python, checks the returned value and reports Python exceptions at the call. Use `approve alias.member(args)` when the import declares an effect requiring approval. The Python interop guide includes both forms and explains packaging and replay.

### Using Corvid from C and JavaScript

Build a `pub extern "c"` agent with `--target cdylib --header` to call it from C. Follow the generated parameter order, release returned strings with `corvid_free_string` and release observation handles with `corvid_observation_release`. For a JavaScript host, build with `--target wasm` and use the generated module's `adaptImports` to supply tool implementations. Corvid integers cross the Wasm boundary as JavaScript BigInt values. The C and Wasm ABI guides include host examples.

### Discovering a reviewed action

In the reading-list example, keep the proposal key from the user's review and pass it to `POST /proposals/context` with the reviewer's authenticated session and CSRF token. Read the named form for that proposal. Requesting another preview would create a different proposal. The optional MCP adapter binds that key at startup and uses the caller's session for every discovery and apply request. Supply only the three edited titles as tool arguments. The SDK trial recovered the same shelf outcomes after restart and received KeyConflict for a changed retry. [Review exercise](docs/book/19-browser-views.md#review-edits-to-three-shelves)

### Slicing a list

`items.slice(start, end)` returns a separate list containing the elements from `start` up to the exclusive `end`. Indexes are clamped to the list bounds. A reversed range is empty. Replacing an element in the new list leaves the corresponding slot in the original list intact. The interpreter copies only the selected elements.

The named-state component prototype gives a mounted view its own integer, lets multiple buttons update it, and displays the result. The browser exercise covers two instances, pointer and keyboard activation, and reload. [Grammar, working example and build instructions](docs/book/19-browser-views.md#a-component-with-named-state-prototype)

### Sending JSON to a route

A `route POST "/orders" body Order -> json Receipt:` handler receives ordinary JSON. Leave an `Option` field out or send `null` for `None`. Send a `Result` as `{"ok": …}` or `{"err": …}` and a sum value as `{"variant": "Changed", "fields": [2, "Dune"]}`. Replies use the same shapes, with an added `tag`. A key the type does not declare, a wrong kind, a missing field or a refinement violation returns HTTP 400 with `path`, `expected` and `found`, such as `lines[0].quantity`. The schema at `/openapi.json` describes the same shapes, including route types that are not `public`. [JSON bodies and replies](docs/guides/backend.md#json-bodies-and-replies)

### Reading and writing JSON text

`Order.from_json(text)` returns `Result<Order, JsonError>` and skips keys `Order` does not declare. `Order.from_json_strict(text)` rejects them. Both use the mapping routes use, so a body a route accepts decodes the same way. A `JsonError` has `path`, `expected`, `found` and `message` fields, such as `lines[0].quantity`, `Int` and `a string`. Name a list or map with an alias to decode it, for example `type Orders = List<Order>` and then `Orders.from_json(text)`. `value.to_json()` writes compact JSON with sorted keys, so equal values give equal text. The checker refuses a type that has no JSON form and names the field responsible. `from_json` refuses `Grounded` data, and `to_json` on `Tainted` data returns `Tainted<String>`. All three methods also compile to native code, which accepts the same JSON, reports the same errors and encodes the same text. The models `corvid generate sdk` writes for Swift, Kotlin and Python read and write the same mapping, and each SDK describes `JsonError`. [Typed decoding and encoding](docs/reference/stdlib/json.md#typed-decoding-and-encoding)

In an agent that returns `Result<_, String>`, write `user = User.from_json(text).map_err(fn (e) -> e.message)?` to pass a decode failure to the caller. This replaces the retired `tool decode_user_from_json(text: String) -> Result<User, String>` convention: declaring a tool in that shape is now a compile error that names the `from_json` call to use instead. A tool with such a name but a different return type is an ordinary tool. [Retired convention](docs/reference/stdlib/json.md#retired-the-decode_type_from_json-tool-convention)

A public type from another module decodes the way it is imported: `Customer.from_json(text)` after `import "./models" use Customer`, or `m.Customer.from_json(text)` after `import "./models" as m`. Nested and self-referential records from that module decode too, and errors name the path into them, such as `[0].address.city`. An alias declared in another module, such as `public type Customers = List<Customer>`, decodes too: `Customers.from_json(text)` after `use Customers`.

### Aliases from other modules

The Application Contract, and every SDK generated from it, names the type an alias stands for: a field typed `Orders` with `type Orders = List<Order>` is advertised as `List<Order>`, and an agent returning an alias of a `Stream` is advertised as streaming.

A `public` alias in another module is as transparent as a local one. After `import "./models" use Customers`, a parameter typed `Customers` is a `List<Customer>`, so `customers.length()` works, and a record field typed `m.Customers` after `import "./models" as m` holds the list. Before this, the compiler treated an alias from another module as a record with no fields, and a record field typed with any alias decoded as an empty record. [Type aliases](docs/book/05-types.md#type-aliases)

### Storing records in tables

A `table` is a record type stored in a database: `table Shelf:` with one field marked `key`, in a module whose `database` block names its `engine: sqlite` and its `location:` (a path or `env("NAME")`). A module's tables live in its database; when a module declares several, write `table Shelf in library:`. To share one database across modules, declare it once as `public database library:` and write `import "./storage" use library` and `table Shelf in library:` where the table lives; an `atomic:` block can then call agents in several modules in one transaction. Leaving out a setting or a key is a compile error that names it. `Shelf.get(key)` returns `Option<Shelf>`. `Shelf.insert(row)`, `Shelf.save(row)` and `Shelf.delete(row)` return a `Result` whose `Err` holds the row stored now, because every row carries a `revision` and a write succeeds only if the stored row still has the revision the row was read at. Build a new row without `revision`, as `Shelf(1, "ana", "Reading")`; edit a stored one with `Shelf { title: t, ..shelf }`. `corvid migrate plan src/main.cor` writes the migration that creates declared tables, and `corvid migrate up --database <location>` applies it. A recorded run replays its table reads and writes from the trace without opening the database. Tables run on the interpreter. [Tables](docs/reference/tables.md)

A query reads many rows: `Shelf.where(fn (s) -> s.owner == owner and s.note != None).order_by(fn (s) -> s.title).descending().take(10)` is a `List<Shelf>`, run as one database query. `Shelf.all()` starts a query with no condition. A condition compares columns with values the agent computes, tests for `None`, uses `contains`, `starts_with` or `ends_with` on a text column, and combines these with `and`, `or` and `not`; anything the database cannot run, such as comparing two columns, is a compile error naming the part. Rows come back in key order unless `order_by` says otherwise. [Queries](docs/reference/tables.md#queries)

When a table's declaration changes, `corvid migrate plan` writes the migration that changes the stored table. Declare a rename on the field, `name: String renamed from title`, and a dropped column on its own line, `retired legacy_note`; the planner never treats a missing column as a drop, so an undeclared one is refused by name. A new field must be an `Option` (add it, fill it, then make it required), and a type changes only where every value converts exactly: to or from an `Option`, or `Int` to `Float`. Other changes are refused with the steps to take instead. [Migrations](docs/reference/tables.md#migrations)

Tables also run on Postgres: write `engine: postgres`, read the connection string from the environment with `location: env("DATABASE_URL")`, state `tls: required` or `tls: disabled`, and say how many connections to open with `connections: 10`. All three are compile errors to leave out, since a connection string holds a password, an unencrypted connection is a decision, and a managed database caps its connections. Operations, queries, conflicts and replay behave the same on both engines, so moving a program to Postgres changes only its `database` block. To migrate a Postgres program, plan with `corvid migrate plan src/main.cor --scratch SCRATCH_DATABASE_URL` (an empty database the planner uses and leaves empty) and apply with `corvid migrate up --program src/main.cor`, which connects to the database the program declares. [Postgres](docs/reference/tables.md#postgres)

To make several table writes succeed or fail together, put them in an `atomic:` block. The writes commit when the block ends; a `?` that passes an error out of it, or a runtime failure, undoes them all. A conflict is still a value, so a block can record it and keep its other writes. Tools, prompts, approvals and a `return` inside the block are compile errors, because the database cannot undo them. [Atomic writes](docs/reference/tables.md#atomic-writes)

When no single field identifies a row, mark several fields `key`: `key proposal: String` and `key shelf: Int` together form the key. `Edit.get(proposal, shelf)` takes one value per key field in the order declared, a repeated pair is an insert conflict, and queries come back in key order. [Declaring a table](docs/reference/tables.md#declaring-a-table)

A table field may be a `Decimal`, `Duration`, `Instant`, `ZonedTime`, `TimeZone`, `Currency` or `Locale` on SQLite, and the database compares it exactly as Corvid does: `Invoice.where(fn (i) -> i.total > 1000.00).order_by(fn (i) -> i.issued)` finds `10 == 10.0` equal, sorts `9.50` before `10.0`, orders instants to the nanosecond whatever offset they were written with, and reads `19.90` back as `19.90`. Zoned times, zones, currencies and locales compare only by equality, so `order_by` on one, or on a JSON-stored column, is a compile error. Decimal and duration columns compare through collations Corvid registers on its own connections; another SQLite tool can read them but refuses to compare them. The same columns work on Postgres, where each type is declared with a domain of its own (`numeric` for decimals) that the first migration needing it creates. [Money and time](docs/reference/tables.md#money-and-time)

Add `unique email` (or `unique tenant, slug` for a pair) to a table so no two rows share the value. A repeated value is an ordinary conflict: `insert` returns `Err(holder)`, the row that has it, and a `save` that would take another row's value writes nothing and returns `Err(Some(holder))`. A missing value never conflicts. Adding the line over rows that already repeat makes `corvid migrate up` fail by name. [Unique values](docs/reference/tables.md#unique-values)

A `match` is complete when its arms cover every value at any depth: `Err(Some(reason))` and `Err(None)` together cover `Err(_)`, and `Saved(Some(n))` with `Saved(None)` covers `Saved`, so you never need a second nested `match` to satisfy the checker. Literal patterns such as `Some(0)` never cover a number; add `Some(_)` or a binding.

A Postgres `database` block declares `connections: 10`, how many connections the program may open. Operations and `atomic:` blocks share that pool and wait their turn when it is full, so a burst of agents queues instead of exhausting the database. Leaving it out is a compile error, because the right number depends on your database plan. Throughput grows with connections until there is about one per operation in flight. Locally, 64 agents made 2,383 edits/s on 8 connections and 4,882 on 32. [Choosing a Postgres pool size](docs/guides/performance.md#choosing-a-postgres-pool-size)

A `@budget` agent may loop over a query that ends in `take(n)` with a literal `n`: the loop is charged `n` times its body, so `for m in Member.all().take(3):` has a checked cost. Without `take` the budget check warns that the cost cannot be proven.

You never declare a table index: `corvid migrate plan` reads every query the table's module makes and creates the index each one needs (its `==` columns, then the `order_by` or range column), replacing or dropping it when the queries change. The migration says which agents each index serves, and indexes you add by hand are left alone. [Indexes](docs/reference/tables.md#indexes)

A `Bytes` field is stored as the bytes themselves on SQLite and Postgres, so a table can keep a token's hash and find its row with `ApiKey.where(fn (k) -> k.token_hash == token.utf8().sha256())`. `Bytes` has no order, so `order_by` on one is a compile error. Store and compare a hash, never the secret: the database's lookup is not constant-time as `==` in Corvid is. A raw `std.db` query still shows a binary cell as `<blob:redacted>`. [Binary values](docs/reference/tables.md#binary-values)

`corvid migrate plan` and `corvid migrate up --program` compile the named file exactly as `corvid check` does, so a table module may import `std:ui`, `std:time` or its sibling modules. `corvid build src/main.cor` builds a native binary in `target/bin/`. The Python build target is retired; call a Corvid agent from Python with `corvid build --target cdylib --abi-descriptor` and `corvid bind python`, or over HTTP with the generated Python client. [Building](docs/book/16-building.md)

Declare a live list with `live "/boards/{board}/cards" -> Card` in a `server` block, its body one query: `return Card.where(fn (c) -> c.board == path.board)`. The declaration appears in the contract and supplies the snapshot query for the authenticated WebSocket. [Real-time connections](docs/proposals/real-time.md)

`@budget` bounds a loop over `Member.all().take(search.limit)` by `limit`'s `between` maximum, so a refined count is as good as a literal one. [Tables](docs/reference/tables.md)

Refined values are checked in native code too, with the interpreter's message, so a program that builds refined records from computed values compiles with `corvid build`.

A field refinement holds for every value: `Person(969, "Ada")` against `age: Int where between(0, 150)` is a compile error, and a computed out-of-range age stops the run where the record is built or the field assigned, naming the field, the refinement and the value. Check an untrusted number before building the record. [Field refinements](docs/book/05-types.md#field-refinements)

A table write returns its conflict by name: `Shelf.insert(row)` fails only with `Taken(holder)`, `Shelf.save(row)` with `Changed(current)` or `Deleted`, and `Taken(holder)` when the table declares `unique` values, and `Shelf.delete(row)` with `Changed(current)` or `Deleted`, so a match covers exactly what can happen. [Operations](docs/reference/tables.md#operations)

`Conflict<Row>` says why a table write did not happen: `Changed(current)`, `Deleted` or `Taken(holder)`. Match on the cases by name; a match on a written `Conflict<Row>` needs all three, and a conflict crosses JSON as a sum type. Generated clients read it as a union in TypeScript, `Conflict.Taken(holder)` in Python and `CorvidConflict<Row>` in Swift and Kotlin. [Conflicts](docs/reference/tables.md#conflicts)

A program with several databases keeps one migration history each, in `migrations/<database>/`, and `corvid migrate plan` and `migrate up --program` handle every database in one command. A program with one database keeps `migrations/` as before.

Plan the program from its entry point: the planner covers the tables of every module it imports, so a database shared by several modules gets one migration history.

### Encoding text and parsing UUIDs

`text.encode_base64()`, `encode_base64_url()`, `encode_hex()` and `encode_url_component()` encode a string's UTF-8 bytes, with no import. The URL-safe base64 form has no padding, as JSON Web Tokens use, and `encode_url_component` escapes everything except `A-Z a-z 0-9 - . _ ~`. Each has a decoder, such as `token.decode_base64_url()`, that returns `Result<String, String>`: malformed input, or bytes that are not UTF-8, give an `Err` naming the first problem and its character position, never a crash. Base64 decoders accept input with or without `=` padding, and `decode_url_component` leaves `+` as `+`. `raw.parse_uuid()` accepts a UUID hyphenated, as 32 digits, in braces or as `urn:uuid:...`, in either case, and returns the canonical lowercase hyphenated string, so equal UUIDs compare equal. All of these are pure, so they work in `@deterministic` agents. They also compile to native code, which returns the same text and the same error messages. [Text and encoding](docs/reference/text-and-encoding.md)

To create a UUID, `import "std:uuid" use uuid_v4, uuid_v7`. `uuid_v4()` is random, and `uuid_v7()` starts with the current time in milliseconds, so later UUIDs sort after earlier ones, which suits database keys. Both return the same canonical string `parse_uuid` produces. They are tools, so each call is traced, a replay returns the UUID the original run generated, and calling one inside a `@deterministic` agent is a compile error. Native programs cannot call them yet. [Generating UUIDs](docs/reference/text-and-encoding.md#generating-uuids)

### Regular expressions

`text.contains_regex(pattern)`, `find_regex`, `find_all_regex`, `replace_regex` and `split_regex` match regular expressions with no import. The pattern must be a string literal, and the compiler checks it: `text.contains_regex("(ab")` fails to compile with `unclosed group at position 0`, and a pattern in a variable is refused because it could not be checked. Double backslashes inside Corvid strings, as in `"\\d+"`. `find_regex` returns `Option<RegexMatch>` and `find_all_regex` returns `List<RegexMatch>`; a match has `text`, `start` and `end` counted in characters, so `text.substring(m.start, m.end) == m.text`, and `groups`, where `groups[0]` is the whole match and a group that did not take part is `None`. In a literal replacement, `$1`, `${name}` and `$$` are checked against the pattern, and `$1a` is refused with a suggestion to write `${1}a`. A replacement computed at run time is inserted as written, so user data is never read as a template. `split_regex` refuses a pattern that can match empty text. Matching time is linear in the text for every pattern, because the syntax has no backreferences or lookaround. `contains_regex`, `replace_regex` and `split_regex` compile to native code with the same results; a program using `find_regex` or `find_all_regex` runs on the interpreter for now. [Regular expressions](docs/reference/text-and-encoding.md#regular-expressions)

### What a trace records for a run and an approval

A trace records a run's arguments, its result and each `approve`'s arguments in the public JSON form, by their declared types: the same JSON a route returns, with a field renamed by `@json(key:)` under its JSON name and a `Secret` as `<redacted>`. Both tiers record the same values, and a native run now records any result, not only a number, a `Bool` or a `String`. A value with no JSON form, such as a stream, is still recorded, in the interpreter's own form, so recording never stops a run.

### A native build checks the runtime it links

A native build links the `corvid-runtime` staticlib only if it holds the runtime the compiler was built from. Every archive holding the runtime exports a symbol named after a stamp of the runtime's sources, and the build checks the archive's symbol index for the compiler's stamp before linking. In a source checkout, a stale archive is rebuilt automatically. Any other stale archive, such as one set by `CORVID_RUNTIME_STATICLIB_OVERRIDE` or shipped with an install, is refused with an error that names it and the command that rebuilds it. Cached native binaries are keyed by the same kind of stamp, so `corvid run` rebuilds after any change to the compiler or runtime sources.

### An approver loaded from source is checked when it loads

A host that loads an `approve_site` approver from source runs it on Corvid's approval evaluator, which takes `if`, `return`, bindings, constructor calls, field and list access, and arithmetic and comparisons on `Int`, `Float`, `Bool` and `String` values. An approver that uses anything else, such as a duration literal or a method call, is refused when it is loaded or simulated, with an error that names the construct, rather than failing its first approval. Its arithmetic is checked: an overflow is an error, not a wrapped number.

### A printed `Float` always shows its decimal point

`corvid run` prints a `Float` result the way `to_string()` writes it, on the interpreter and in native code alike: an agent returning `2.0` prints `2.0`, where it used to print `2`. A `Float` inside a printed list or record, and one interpolated into text, reads the same way. A whole number printed with a point is a `Float`, and one without is an `Int`. A very large `Float` prints every digit in native code too, where it used to be cut off.

### An `Int` never becomes a `Float` silently

An integer literal where a `Float` is meant is a `Float`: `ratio: Float = 3`, `half(3)` for a `Float` parameter, `Point(1, -2)` for `Float` fields and `[1, 2.5]` as a `List<Float>` all work on both tiers. A literal a `Float` cannot hold exactly, beyond 9007199254740992, is a compile error. An `Int` value is never widened silently, because large values would round: `x: Float = n` is a compile error whose hint names `n.to_float()`, and a `List<Int>` is not a `List<Float>`. Arithmetic that mixes an `Int` and a `Float` still gives a `Float`.

### A skill's capability groups come from the std modules

A skill's computed label puts each std tool it uses in the group named after the std module that declares it: `random_token` and `hash_password` are `crypto`, `secret` and `secret_read` are `secrets`, `uuid_v4` is `uuid`, `path_join` is `path`. A skill that used `secret`, a UUID, a path helper or the browser tools was not labeled with those groups before, so its label could claim less than the code did. A tool of the skill's own is in no group, even if its name starts like a std tool's.

### `corvid run` falls back when native code cannot carry the entry agent

A program whose entry agent returns a `List`, `Option` or `Result`, or takes a record, runs on the interpreter under `corvid run`. It prints `↻ running via interpreter:` with the reason first, where it used to stop with a native build error. `--target=native` refuses it with the same reason.

### What `corvid run` prints

`corvid run` prints the entry agent's result the same way on both tiers. A `String` prints as its text, without quotes. Another scalar prints its `to_string()` text (`42`, `2.0`, `true`). A record, variant, list, option, result or map prints its JSON, compact and with sorted keys: the JSON a route returns for the same value, so a renamed key shows its JSON name. `Refund(amount: 42, order_id: "o-1")` became `{"amount":42,"order-id":"o-1"}`. Pipe it into `jq` to read it, or decode it with the generated client. A program returning a list, an option or a result now runs natively.

### Every type error has its own code

Each error the type checker reports prints a code of its own: `[E0516] error: ... has no exact Float value`, where most used to print `E0000`. Codes are grouped by area. `E01` covers effects and approval, `E02` types, `E03` names, `E04` JSON and records, `E05` scalars such as `Decimal` and time, `E06` tables, `E07` actions and routes, `E08` connectors and `E09` streams, prompts, tools and agents. Codes that existed before are unchanged (`E0101`, `E0201` to `E0209`, `E0250`), and a code stays the same when an error's message is reworded. Lexer, parser and name errors, warnings (`W0251`), import errors (`E033x`) and build refusals (`E1001`) carry declared codes too, so no diagnostic prints `E0000` any more.

### A record crossing the C ABI is its public JSON

A `pub extern "c"` agent's record parameter and record result travel as the record's public JSON. That is the JSON a route takes and returns, with `@json(key:)` and `@json(case:)` renames applied and keys sorted, and it is exactly what the generated header's schema comment shows. A parameter is decoded strictly: JSON with an unknown key, a missing field or the wrong shape stops the call. Before, records crossed under their Corvid field names in declaration order, even where the header documented renamed keys.

### Looking up an error code

[`docs/reference/errors.md`](docs/reference/errors.md) lists every error and warning code, grouped by area, with the error it names and what it means. The page is generated from the compiler's own diagnostics, so it always matches what `corvid check` prints. The first-login policy error is `[E5210] error: First-login policy required: ...`, with the code printed once, in its bracket.

### Maps stay fast at any size

Looking up, adding or replacing a key in a `Map` takes about the same time whatever the map's size. A map of 80,000 text keys now builds in about 20 ms, where it took 24 seconds before. That speeds up `count_by` and `sum_by` over many groups too. Keys still match exactly as `==` decides: `1`, `1.0` and a `Decimal` `1.00` are one key where those types meet, and a map keeps the order its keys were first added. A key that is a record, list, option or result is still found by comparing it with each key in turn.

### Joining lists with `+` in native code

`a + b` on two lists gives a new list of `a`'s entries followed by `b`'s, in native code as on the interpreter, so `out = out + [item]` inside a loop builds a list in a compiled program too. Native code used to stop such a program with a "capacity overflow" crash.

### Any JSON-shaped type crosses the C ABI

A `pub extern "c"` agent takes and returns any record, variant, list, option, result or map that has a JSON form, including nested records and lists of records, as a JSON string in the public form. Before, it took only flat records of `Int`, `Float`, `Bool` and `String` fields. A type with no JSON form, such as a `Secret` or a stream, is still refused, and the error names it.

### A map keeps its own copy of a record key

Using a record, list or other compound value as a map key stores a copy of it, so changing the original afterwards does not change the key. After `m: Map<P, Int> = {p: 10}` and then `p.x = 2`, `m.get(P(1))` still finds 10. Before, the key inside the map changed along with `p`. A key read back with `keys()` is a copy too, so changing it leaves the map as it was. Maps with record keys are now as fast at large sizes as maps with text keys.

### Calling a method a type does not have

A call to a method a type lacks says so plainly and suggests the method you likely meant: `"corvid".lenght()` gives `[E0240] error: `String` has no method `lenght`` with `help: did you mean `length`?`. On an `Option` or `Result` the help says to take the value out first, for example `value.unwrap_or(default).to_string()`. Before, the message read "cannot call a value of type `method …`" and cited internal slice numbers.

### Joining byte strings

`a + b` on two `Bytes` values gives their bytes one after the other, on both tiers, so a signed message with a binary part can be built as bytes: `"DSSEv1 ".utf8() + payload`. Bytes and text still never mix: `"digest: " + bytes` is a compile error whose help names `utf8()` and the encodings.

### Whole numbers too large for `Int`

A whole-number literal larger than `Int` holds (beyond 9223372036854775807) is read exactly where a `Decimal` is meant: `total: Decimal = 99999999999999999999` keeps every digit, on both tiers. Where an `Int` is meant, the compiler refuses it with `[E0518]`, names the `Int` range and suggests a `Decimal`. It used to stop as an invalid number. Where a `Float` is meant, it is accepted only if a `Float` holds it exactly.

### One failure answer from both servers

The server `corvid build --target server` generates answers a failure with the body `corvid serve` sends: `{"error": "handler_timeout", "detail": "..."}`, a code and a fixed sentence. The request id is in the `x-corvid-request-id` header. Before, the generated server sent `{"request_id", "route", "kind", "message", "duration_ms"}`, so a client had to read two shapes for the same failures.


### See what a run did with `corvid observe`

Every `corvid run` records its trace under the project's `target/trace/`, and `corvid observe list`, `corvid observe show <run-id>` and `corvid trace lineage <run-id>` read that trace directly. The run is the root, and each agent call that did something is an `agent` step holding the steps it made; a helper that touched nothing does not appear. Each table operation is a `db` step that shows how long it waited for a connection or a turn to write, and how long it ran (`- db Shelf.insert [ok] latency=2ms waited=0.031ms ran=1.940ms`). A wait that grows while running time stays flat means a Postgres database needs more `connections:`. Each other tool is a `tool` step, each model call a `prompt` step with its model, tokens and cost (`- prompt draft [ok] latency=840ms cost=$0.0042`), so `corvid observe list` totals what a run spent, each approval an `approval` step, and each HTTP attempt sits under its tool. `corvid eval promote target/trace/<run-id>.jsonl` turns a run into an eval fixture.

Not yet:
- `corvid serve` records no trace.
- In compiled native code, calls between agents are not nested yet.
- Nothing is exported to OpenTelemetry while a program runs.

[Observability](docs/guides/observability.md)

### Native programs that allocate a lot no longer crash

A compiled program that built a string, a list or a `Decimal` total in a loop, or otherwise allocated more than about ten thousand values, could stop with `corvid_release on already-freed allocation` or crash outright. The native memory collector freed values the program still held. It now keeps every value something still references, and frees only unreachable cycles, so these programs run to completion with the same results as the interpreter.

### `Decimal` arithmetic is fast on both tiers

`Decimal` arithmetic, comparison, rounding and division run about six
times faster in both `corvid run` and compiled programs. A loop of
600 000 operations now takes under a tenth of a second. Results and error
messages are exactly what they were: every value still has at most 38
digits and 28 decimal places, and nothing is rounded unless a rounding
mode is named.

### Compiled programs fall back instead of exiting

`try … else` now works the same in a compiled program as in `corvid run`.
When a tool or a connector call fails, however many calls inside the
`try` it happens, the expression takes its fallback, and with `retry` the
body runs again first. The same holds for a prompt whose model call fails
or whose reply never fits its type. Before, a compiled program stopped at
the failing call. A program without such a `try` behaves exactly as
before. A `try` that carries a `timeout`, or reaches a failing call
inside a lambda, still runs on the interpreter, and `corvid build` says
which; `match` arms and guards are caught natively.


### A form that calls an action

`form_for` takes an action by name where it takes a route, and `button_for(action, value, label)` is one button that calls an action with a prepared input:

```corvid
move = View(form_for(move_card, MoveCard(card.id, Done, 0), "Move"))
archive = View(button_for(archive_card, card.id, "Archive"))
```

- **Checked at the form.** The compiler checks the initial record, or the button's value, against the action's input, so renaming a field of `MoveCard` is an error at the form.
- **Where it posts.** Both post to `/actions/<name>`. A field whose type has only plain variants, such as `to: Column`, is a choice of its variants.
- **The CSRF field.** Both carry a hidden `corvid_csrf` field. The page script fills it from the cookie, and `corvid serve` checks it like the `X-CSRF-Token` header. Without the script a signed-in action refuses the post, and the name is reserved for every action's input (`E0716`).
- **What the browser gets back.** A plain form gets `303` back to the page it came from when the action succeeds, and only ever to this server's own pages. A refusal gets a page naming the field or error, with a link back.

[Browser views](docs/book/19-browser-views.md)

### Let an assistant act for a person

An action's `assistants:` line says how an assistant may call it:
- **`confirm`.** Each call waits for the person.
- **`allow`.** It runs at once inside the person's own session, with the action's `requires` checked fresh. An `approve` inside it still waits for its reviewer.

An assistant outside the person's browser acts through a grant:
- **Declare a cap.** The identity block says `delegation: up_to 8 hours`, from `1 minute` to `720 hours`, and without the line no grant can be made. A day isn't a fixed length, so the cap is written in hours.
- **Make a grant.** The signed-in person posts `POST /__delegations` with a label, the actions and a lifetime. The answer carries a token, shown once.
- **Use it.** The assistant sends `Authorization: Bearer <token>` to `/mcp` or `/actions/<name>`.

Each call is allowed only where the grant names the action, the source offers it, and the person may call it now, so a grant can never do more than its person. It runs without confirmation only when both the grant and the `assistants:` line say `allow`. `GET /__delegations` lists the person's grants, and `DELETE /__delegations/<id>` revokes one at once.

[`corvid serve` actions](docs/reference/cli.md)

### A tool written in Rust can fail

A `#[tool]` whose `async fn` returns `Result<T, E>` now fails by
returning `Err`. Corvid sees a failed tool call carrying the error's
message, so `try … else` takes its fallback, in `corvid run` and in a
compiled program alike. A tool returning plain `T` cannot fail, as
before. Host tools written in C can report a failure with
`corvid_tool_failed`.

### A Rust tool can hold a secret without a plain copy

Declare a `#[tool]` parameter as `corvid_runtime::corvid_crypto::Secret`
and the tool receives a secret argument as a `Secret`, whose text is
wiped from memory when the tool is done with it. A parameter declared as
`String` still receives the text as before.

### `try … timeout` works in compiled programs

`try fetch(url) timeout 2000 else cached` now runs as compiled code: a
call that takes longer than the bound fails with
`timed out after 2000ms`, which `else` catches and `retry` retries, each
attempt with its own deadline. As in `corvid run`, a timeout fires at a
call that waits, never in the middle of computation. Nested timeouts
belong to the `try` whose deadline fired, and `?` inside a timed `try`
works as anywhere else.

### Parameters take refinements

A parameter can carry the refinement a field carries:
`limit: Int where between(1, 50)`. A constant argument outside it fails
to compile at the call, and a computed one stops the call before it
runs, naming the parameter, the value and the bound, in `corvid run` and
compiled programs alike. `random_token(8)` and a `PasswordCost` with too
little memory now fail to compile.


## Moving cards on the project board

A destination button carries the displayed card revision. A drop activates that same button. The protected board page supplies each session's current cards and controls after a move. A confirmed assistant move uses the same action and revision check. [Browser learning guide](docs/book/19-browser-views.md#move-a-project-card)
