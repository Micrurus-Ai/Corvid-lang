# Native model inference (B51)

**Status:** agreed with changes by frontend development, 2026-11-28 ([review-brief item 12](frontend-review-2026-11-27.md#12-native-model-inference-import-model-and-tensor-b51), recorded in efa8c4c1). The changes are folded in below under "Agreed with frontend development".
**Owner:** AI (Mac session), launch track step 10, the head of group C.
**Roadmap:** B51 in [backend-ai-roadmap](../backend-ai-roadmap.md); [running models](../ml-ecosystem.md#running-models). B54 (generation constrained to declared types) builds on it.

## The problem

To run a classifier, an embedding model, a small language model or speech recognition today, a Corvid program calls out to Python or to a hosted API. That has several costs:
- the app needs Python installed, or a network and a key;
- nothing checks that the input has the shape the model expects, so a mistake fails hours later or silently gives garbage;
- nothing records which model file made a prediction, so a result cannot be traced or replayed.

## The design

```corvid
import model "models/sentiment.onnx" hash:sha256:"9f2c…" as sentiment effects: local_inference
import model "models/qwen2.5-0.5b-instruct-q4.gguf" as local_chat effects: local_inference

effect local_inference:
    latency_ms: 40
    cost: $0.00

type Review:
    text: String
    stars: Int

prompt summarize(review: String) -> Review:
    route:
        _ -> local_chat
    """
    Summarize this review and guess its stars: {review}
    """

agent score(features: Tensor<Float32, [1, 8]>) -> Tensor<Float32, [1, 2]>:
    return sentiment(features)
```

- **A model file is a typed function.** `import model "<file>" as <name>` reads the file when the program is checked:
  - The format comes from the extension: `.onnx`, `.gguf`, or a `tokenizer.json`. The compiler knows it for certain, so the source does not repeat it.
  - An ONNX model becomes a function whose parameters and result are its declared inputs and outputs, with their element types and shapes. A wrong shape known at compile time is a compile error. One input and one output are positional; several outputs become a record with a field per output name.
  - A GGUF model becomes a model name that prompts route to (`route: _ -> local_chat`), as a declared `model ollama_local:` is today, and that `CORVID_MODEL` can name. Its context length is read from the file, so a prompt the compiler can show is too long for it is refused.
- **`Tensor<Element, [dims]>`**, the smallest tensor that makes shapes checkable. Element types are `Float32`, `Float64`, `Int64`, `Int32` and `Bool`, matching what model files declare. A dimension is an integer, or a name for one the model leaves open (`[batch, 8]`). A tensor is built with `Tensor.of(values, [1, 8])` and read with `.shape()` and `.to_list()`. A shape that is only known at run time is checked before the call and refused as a typed failure, never passed to the model. B34 (tensors with checked shapes) extends this type; it does not replace it.
- **Identity and provenance.** The import records the file's SHA-256 when the program is checked. A `hash:sha256:` pin, the same clause as for remote imports, makes a changed file a compile error. Each call is a trace event naming the model, its hash and format, its inputs and its outputs.
- **Replay without the model.** A replayed run takes each prediction from the trace and never loads the model, as B21's recorded answers answer prompts. A GGUF model answers prompts through the same model registry, so recorded answers, `corvid test` and `--record` work with it unchanged. A `mock` declaration can stand in for an ONNX model in a test.
- **Effects and budgets.** A model import declares its effects with `effects:`, as a Python import does. A call costs what those effects declare, so `@budget(latency: 200ms)` covers local inference as it covers a hosted model. Each call's measured latency is in the trace. A GPU memory dimension follows with declared placement (B37).
- **No bundled model and no download.** The program names a file it ships or the developer provides. Which model a project ships, or what `corvid model pull` fetches (B21 F4), is the owner's decision and is not in this proposal.

## Agreed with frontend development

Frontend development agreed to both spellings, with these changes, all now part of the design:

- **Parsing.** `import model` reuses the existing `model` keyword after `import` and the existing import clauses. A shape list is admitted only as the second argument of `Tensor`, where it cannot be mistaken for a list expression. `Tensor<Float32, []>` is a scalar. A tensor may be nested in another generic (`List<Tensor<Float32, [8]>>`). The VS Code grammar, which colors `model` after `import` as a namespace today, is updated with the parser, under the grammar drift tests.
- **The contract.** Wherever an author exposes a tensor, the contract carries its input and output names, element types and ordered dimensions as structured data, with named dimensions kept by name. A form or a camera can then check a tensor it prepared before sending it.
- **Named dimensions agree within a call.** Two inputs that both say `batch` must have the same batch size, or the call is refused by name. Built 2026-11-28 in `ModelFile::check_inputs`.
- **No exposure by import.** Importing a model never publishes an endpoint, never serves the model file, and never offers anything to an assistant. Only a declared action or route does, under its own policy, as for any function.
- **`Int64` is lossless in JSON.** A JavaScript reader's `JSON.parse` rounds an integer beyond 2^53, so a tensor's `Int64` elements are written as decimal strings in traces and the contract. Traces recorded earlier with plain numbers still replay. Built 2026-11-28, tested with 2^53 + 1 through both `model_call` and `model_result`.
- **Trace-reader fixtures** cover both events, and tell a signature's named dimensions from a recorded value's concrete shape.
- **GGUF routing** leaves a page's action inputs, results and permissions unchanged. Running weights in the browser is a separate placement decision (B37).

## Backends and build cost

Every backend below is pure Rust, so building Corvid needs no C++ toolchain and no download at build time. They sit behind one cargo feature, `local-models`, of `corvid-runtime` and `corvid-cli`.

Measured 2026-11-28 on an Apple M3 (8 cores): a clean release build of each crate alone, in an empty project, with downloads.

| Crate | For | Clean release build | Crates pulled in |
| --- | --- | --- | --- |
| `tract-onnx` 0.21 (0.23 from N1, below) | ONNX inference on the CPU; reading an ONNX file's signature | 126 s | 143 |
| `candle-core`, `candle-nn`, `candle-transformers` 0.8 | GGUF language models, safetensors weights, Whisper; Metal with the `metal` feature | 77 s | 120 |
| `tokenizers` 0.21 (default features off, `fancy-regex`) | Hugging Face tokenizers, for token counts and model input | 31 s | 85 |

N1 moved to `tract` 0.23.11. 0.21 had two advisories (GHSA-h668-6x6g-f8r5, a path traversal through an ONNX file's `external_data` location; GHSA-x5mv-8wgw-29hg, an out-of-bounds read in the NNEF parser).

Many of those crates are already in the workspace (serde, rayon, the protobuf and numeric crates), so the cost added to Corvid's own build is less than the sum, and N1 measures it again. Each slice pulls in only its crate: N1 needs `tract-onnx`, N2 `tokenizers`, N3 and N4 `candle`.

- **Off for workspace development, on for releases.** `cargo build` in the repository leaves `local-models` off, so nobody pays for it on every build. The release workflow turns it on by name, so every published `corvid` has it.
- **Narrowed by refusing.** A `corvid` built without the feature checks a program that imports a model and refuses it: "this corvid was built without local models; install a release, or build with `--features local-models`". It never falls back to a hosted model.
- **Faster native backends later, by name.** ONNX Runtime (`ort`) adds CoreML, CUDA and the full operator set, and llama.cpp adds the widest GGUF coverage. Both build C++ or download binaries, so they come as separate opt-in features (`onnxruntime`, `llama-cpp`), chosen in `corvid.toml` per model, never picked silently. Listed in the slices.

## Tests

No test downloads a model. An ONNX test model is built in the test from `tract-onnx`'s protobuf types: a two-layer network of a few hundred bytes with known weights, so its outputs are exact. A GGUF test model is a tiny random-weight model written in the test with candle's GGUF writer, small and deterministic. Whisper is tested the same way with a tiny model. A fixture is committed only if it is under 100 KB.

## Alternatives considered

- **ONNX Runtime as the default backend.** It has the widest operator coverage and GPU support, but it downloads a prebuilt C++ library at build time or needs one installed. That would put a network and a C++ dependency in every build. It stays an opt-in backend.
- **llama.cpp as the default GGUF backend.** It is the fastest and covers the most architectures, but its CMake build adds minutes to every clean build. candle runs the common architectures (Llama, Qwen, Mistral, Phi) in pure Rust with Metal.
- **A `model` block with a `file:` field** instead of an import. A model file is something the program brings in from outside, as a module or a Python library is, so `import` is the one obvious way. It also reuses `hash:`, `as` and `effects:` with the meaning they already have.
- **A value-level `Predicted<T>` wrapper** carrying the model's identity on every value, as `Grounded<T>` carries sources. Every arithmetic step on a prediction would need an unwrap, for a fact the trace already holds per call. Revisit if B33 (personal data) or B53 (vision) needs it on values.
- **Tensors as `List<List<Float>>`.** Shapes cannot be checked, and `Float` is 64-bit while most models take 32-bit input, so every call would round silently.

## Across the tiers

- **Backend:** a model is a typed function, a call is budgeted and traced, and a deployed binary needs no Python.
- **AI:** local language models answer prompts through the same routing, recorded answers, replay and evaluations as hosted ones. An assistant's action can call a local model with the same approval and budget rules.
- **Frontend:** nothing in this proposal. Running a model in the browser is B37's declared placement.

## N2 in detail: tokenizers

```corvid
import model "models/tokenizer.json" as tok

agent fits(question: String) -> Bool:
    return tok.count(question) <= 512

agent ids(question: String) -> Tensor<Int64, [tokens]>:
    return tok.encode(question)
```

- **Three operations, written as calls on the import:**
  - `tok.encode(text: String) -> Tensor<Int64, [tokens]>`, the ids with the tokenizer's special tokens, as a model takes them;
  - `tok.decode(ids: Tensor<Int64, [n]>) -> String`, special tokens left out (an `Int32` tensor is taken too);
  - `tok.count(text: String) -> Int`.
  Calling the tokenizer itself, or any other name on it, is refused (`E0243`), naming the three.
- **`decode` takes one sequence.** A tensor of rank other than 1 is refused at compile time. A batch is decoded a row at a time, which says what happens, where joining the rows silently would not.
- **Traced and replayed like a model call.** Each operation is a `model_call` and `model_result`, named `tok.encode`, `tok.decode` or `tok.count`, with the file's SHA-256. A replay serves the recorded answer, so a run that branches on `count` replays the same branch. A changed file diverges instead of being served an answer it might not give. There is one trace shape and one replay path for every model file.
- **Effects:** an operation charges the import's declared `effects:`, as a model call does, so `@budget` covers it.
- **No new grammar:** `alias.name(args)` is the existing call form on an import.

Simpler alternatives considered:
- **Builtin methods with no trace.** They are smaller, but a replay with a changed file would silently answer differently, so they were refused.
- **`decode` taking `List<Int>`.** That would be a second spelling for what `encode` returns. `.to_list()` already goes the other way.

**Across the tiers:**
- **Backend:** a server knows a prompt's token count before it calls a model, and can refuse or split it within a budget.
- **Frontend:** nothing yet. A form's "too long" message from the same count is a later step through a declared action.
- **AI:** an assistant sees counts and ids only through declared actions; an import exposes nothing.

## N3 in detail: GGUF language models

```corvid
import model "models/qwen2.5-0.5b-instruct-q4_k_m.gguf" hash:sha256:"…" as local_chat effects: local_inference

prompt summarize(review: String) -> String:
    route:
        _ -> local_chat
    """
    Summarize this review in one sentence: {review}
    """
```

- **A GGUF import is a model prompts route to.** `local_chat` goes wherever a declared `model` goes: in a `route:` arm, a `progressive:` stage, an ensemble, `escalate_to`, and as `CORVID_MODEL=local_chat`. A prompt routed there runs through the same model registry as a hosted model, so traces, recorded answers, `--record`, replay, `corvid test` and evaluations work unchanged. No new syntax: a route target may now name a GGUF import.
- **Everything comes from the one file the hash pins.** The architecture, context length, tokenizer and chat template are all read from the GGUF metadata. No second file can disagree with the model.
  - *Architectures:* `llama` (Llama 2 and 3, Mistral and the others llama.cpp files as `llama`), `qwen2` and `qwen3`, run by candle's quantized models. Any other `general.architecture` is refused by name at the import (`E0339`), naming the ones supported.
  - *Tokenizer:* built from `tokenizer.ggml.*` with Hugging Face `tokenizers`. N3 takes the byte-level BPE files (`tokenizer.ggml.model = "gpt2"`) whose pre-tokenizer it knows exactly: `qwen2` and `llama-bpe` (Llama 3). A SentencePiece file (`llama`) or an unknown `tokenizer.ggml.pre` is refused by name, never tokenized with a guessed rule, because a wrong split gives fluent nonsense with no error. Control tokens (`token_type` 3) are special, so `<|im_start|>` is one token.
  - *Chat template:* `tokenizer.chat_template` is rendered with `minijinja`, with the prompt as one `user` message and `add_generation_prompt` true. A file without a template is given the prompt text as it is. That follows from the file, so it is not a default Corvid chooses.
- **Generation is bounded and stated.**
  - *Stopping:* at the end-of-sequence token, at the end of the file's context, or at the prompt's or model's declared `max_tokens`, whichever comes first.
  - *Sampling:* the declared `temperature` and `top_p`. With no temperature, decoding is greedy, so a local model answers the same text twice. Replay serves the recorded text either way.
- **A prompt that cannot fit is a compile error.** The template's literal text is counted with the file's tokenizer when the program is checked. If it alone fills the context, the prompt is refused (`E0242`). A prompt that overflows only with its arguments fails when it runs, as a typed `LocalModelFailed`, before any token is generated.
- **Costs:** a routed prompt charges the import's `effects:`, as a model call does.
- **Metal** on macOS is a second step of the slice, behind candle's `metal` feature, which the macOS release turns on. Until then, the CPU runs every model.

Simpler alternatives considered:
- **A `tokenizer:` clause naming a `tokenizer.json`.** It is exact by construction. But it adds grammar, and it lets a second file disagree with the model the hash pins. Many published GGUF files ship no `tokenizer.json` at all.
- **A separate `model local_chat:` block with a `file:` field.** That was refused for N1 too; the import already says where the file comes from.
- **Guessing the pre-tokenizer from the architecture**, as some loaders do. It was refused because a wrong guess is silent.

Steps: N3a reads a GGUF file (metadata, tokenizer, template, identity) in `corvid-models`. N3b generates with candle. N3c routes prompts to it, with the compile-time length check, traces, docs and tests. N3d adds Metal. Each step's test model is a tiny random-weight GGUF written in the test.

## N4 in detail: speech to text with Whisper

```corvid
import model "models/whisper-base" hash:sha256:"…" as listen effects: local_inference

type VoiceNote:
    audio: Upload<Audio>

agent notes_from(note: VoiceNote) -> Stream<Segment>:
    for segment in listen.transcribe(note.audio):
        yield segment
```

- **A Whisper model is a Hugging Face model folder:** `config.json` (with `"model_type": "whisper"`), `tokenizer.json` and `model.safetensors`, the shape every published Whisper checkpoint has. candle reads exactly these three files, so nothing is converted or guessed.
  - *The hash pin* covers the whole folder: the SHA-256 of a manifest listing each of the three files with its own SHA-256, in name order. A change to any one of them is `E0340`.
  - *A single whisper.cpp file* (`ggml-*.bin`) is refused by name for now. It is an older format that candle does not read, and reading it would mean a second weights loader.
- **`listen.transcribe(audio)`** takes an `Upload<Audio>` or `Bytes` and returns `Stream<Segment>`:
  - Each 30-second window is decoded as it is reached, so a page can show the transcript as it grows, and a server can stream it.
  - Calling the model itself, or any other name on it, is refused (`E0243`).
- **`Segment` is a compiler-known record:** `start: Duration`, `end: Duration` and `text: Tainted<String>`.
  - *Untrusted by default:* a transcript is what someone said, which may be an instruction meant for an assistant. So its text is `Tainted`. Reaching a prompt, a tool or an action as trusted text takes an explicit `trusted(segment.text)`, which the source shows and the reviewer sees.
  - *The contract* describes `Segment`, so a form, a page or an assistant sees the same shape.
- **Frontend agreement (2026-11-29).** Generated TypeScript exposes `Segment.start` and `end` as the public ISO duration strings. Preserve their exact text and sub-millisecond precision; use the contract's Duration schema for validation. A playback control can convert to its own clock units at display time. Render `text` as escaped plain text. A transcript can carry a visible and accessible "Machine transcript" label once per transcript; individual words need no special color. Rendering grants no trust or assistant authority. An explicit source-level trust decision is still required at a trusted sink.
- **Audio:**
  - *Decoding:* WAV, MP3, FLAC and Ogg Vorbis are decoded with `symphonia` (pure Rust), mixed to mono and resampled to 16 kHz with `rubato`. Those are the formats `Upload<Audio>` accepts. Any other is refused by name when the call runs.
  - *Mel filters:* computed in code with the formula Whisper's own preprocessing uses (Slaney-style, 80 or 128 bins from `config.json`). They are checked against the published filter values in an ignored reference test, as the GGUF tokenizer is.
- **Decoding:** Whisper's timestamp tokens give each segment's start and end. A multilingual model detects the language; an English-only (`.en`) model is English.
  - *Determinism:* decoding is greedy, so the same audio gets the same transcript on the same device.
  - *No guessing:* the temperature fallback Whisper's reference uses for hard audio is not applied silently. A window that fails the reference's quality checks (compression ratio or average log probability) is still returned, marked as such in the trace.
- **Trace and replay:**
  - *What is recorded:* each call is a `model_call` named `listen.transcribe`, with the model's identity and the audio's SHA-256 and length, never the audio itself, and a `model_result` with the segments.
  - *Replay:* it serves the recorded segments for the same audio, without reading the weights. Different audio, or a changed model, diverges.
- **Costs:** a call charges the import's `effects:`, as every model call does.

Across the tiers:
- **Frontend:** an `Upload<Audio>` field is already a form's file picker with the accepted types from the contract. A `Stream<Segment>` route streams to the page as segments arrive.
- **Backend:** transcription runs in-process, with no Python, no network and no key, and the recorded transcript replays.
- **AI:** an assistant can be given a transcript only through a declared action. Because its text is `Tainted`, spoken words cannot steer a prompt or a tool without the author's explicit `trusted`.

Simpler alternatives considered:
- **Returning `String`.** That is the shortest, but it loses the timing a caption or a "jump to" link needs. It also hands an assistant untrusted words as trusted text.
- **`List<Segment>`.** It is simpler to build, but a page waits for the whole recording. A `Stream` gives the same values as they come, and a loop that appends each makes a list.
- **Importing `model.safetensors` and finding the other two files beside it.** It is shorter to write, but the hash would pin only the weights, so a changed tokenizer would go unseen.

Steps:
- N4a: read a Whisper folder (config, tokenizer, weights, manifest hash), and compute mel filters, checked against the published ones.
- N4b: decode audio to 16 kHz mono.
- N4c: transcribe with timestamps, with a tiny random-weight model written in the test.
- N4d: `listen.transcribe`, `Segment`, the stream, trace and replay, docs.

Not in N4: translation (`<|translate|>`), word-level timestamps, and live microphone input (B37 placement). Each is a later step.

## N5 in detail: opt-in faster backends

The pure-Rust backends stay the default and the only ones a release builds without being asked. A faster backend is chosen per model, by name, in `corvid.toml`, and a program never runs on one it did not name.

```toml
# corvid.toml
[models.backends]
scorer = "onnxruntime"      # an ONNX import, run by ONNX Runtime
local_chat = "llama-cpp"    # a GGUF import, run by llama.cpp

[models.onnxruntime]
library = "/opt/onnxruntime/lib/libonnxruntime.dylib"
```

- **Chosen in `corvid.toml`, not in source.** Which engine runs a model is a property of the machine (CoreML on a Mac, CUDA on a GPU server, the CPU in CI), not of the program, so the same source runs on each. An import with no entry runs on its pure-Rust backend (`tract` for ONNX, `candle` for GGUF). The entry's key is the name the program imports the model as; a key that names no model import, or a backend the format has none of, is a check error naming the imports and the backends.
- **Refused by name, never degraded.** A backend this `corvid` was built without (`--features onnxruntime`, `--features llama-cpp`), or a library that cannot be loaded, refuses to start the program and says which. It never falls back to the pure-Rust backend.
- **Loading a native library is explicit.** ONNX Runtime is loaded at run time from `[models.onnxruntime] library`, the path the author or deployer chose; Corvid searches no directories and downloads nothing, at build time or at run time. Omitting `library` while a model names `onnxruntime` refuses to start. (`ort`'s `load-dynamic` mode: no C++ build and no download.) A library older than the ONNX Runtime API Corvid needs is refused with both versions.
- **llama.cpp builds C++.** The `llama-cpp` feature compiles llama.cpp with CMake, so it needs a C++ toolchain, and it is off in releases until the owner decides otherwise. Corvid keeps its own GGUF tokenizer and chat template: the prompt is tokenized by Corvid and the token ids are handed to llama.cpp, so token counts, the constraint's token trie and the context check are the same on both backends.
- **The same everywhere else.** The signature still comes from the file when the program is checked; the hash pin, effects, budgets, traces and replay are unchanged. A `model_call` records the backend that ran it, because two engines can round differently; replay serves the recorded answer whichever backend recorded it.

Across the tiers:
- **Backend:** a model the pure-Rust backends run slowly, or an operator `tract` lacks, runs on ONNX Runtime or llama.cpp without changing the program.
- **Frontend:** nothing changes; a page sees the same typed results.
- **AI:** an assistant's declared action that calls a model behaves the same on every backend, with the backend visible in the trace.

Simpler alternatives considered:
- **A `backend:` clause on the import.** Shorter to find, but it ties the source to one machine's engine, and it would be grammar both sides parse for a deployment choice.
- **Picking the fastest backend built in.** Fewer lines of config, but a program's numbers would change with how Corvid was built, silently. Refused under "no hidden defaults".
- **Downloading ONNX Runtime at build time** (`ort`'s default). Simplest to set up, but every build would fetch a binary from the network. The library is installed by the deployer and named instead.

Steps:
- N5a (built 2026-11-29): `[models.backends]` and its check, ONNX Runtime through `ort` with `load-dynamic` on the CPU, the backend in the trace, and the refusals. A CI job installs ONNX Runtime from its official release and runs the ONNX tests on both backends, which must agree within each output's tolerance.
- N5b: ONNX Runtime execution providers (CoreML, CUDA), named in `[models.onnxruntime] providers`, in priority order. Built 2026-11-29.
- N5c: llama.cpp for GGUF language models, with Corvid's tokenizer, chat template and constraint. Built 2026-11-29.

## N6 in detail: models with several outputs

Written 2026-11-29. Many exported models have more than one output: a classifier gives `logits` and `probabilities`, an encoder `last_hidden_state` and `pooler_output`, a detector `boxes`, `scores` and `labels`. Today such a model is refused (`E0243`).

```corvid
import model "models/detector.onnx" as detector effects: local_inference

agent detect(image: Tensor<Float32, [1, 3, 640, 640]>) -> detector.Outputs:
    return detector(image)

agent boxes(image: Tensor<Float32, [1, 3, 640, 640]>) -> Tensor<Float32, [n, 4]>:
    return detect(image).boxes
```

- **A call returns one record, `detector.Outputs`, with a field per output,** named as the file names it and typed from the file: `found.boxes` is `Tensor<Float32, [n, 4]>`. The model runs once, and every output it computed is there.
- **The type is named after the model,** `detector.Outputs`, written with the qualified type names imported modules already use, so a function can take or return it with no new grammar. It belongs to that model: another model's outputs are another type, even with the same fields, because their numbers mean different things (as `Embedding<model>` does).
- **One output stays a tensor.** `scorer(x)` on a one-output model returns `Tensor<...>` as it does today, so the common case stays the shortest.
- **An output whose name is not a Corvid name** (`onnx::Gemm_12`, `output.1`, a keyword) is refused by name where the model is called or its outputs are named, with the name and a hint to name it in the export. Renaming it silently would hide which output is which. This is a narrowing, filed to widen with a renaming clause on the import.
- **Same as every model call:** traced with each output by name, replayed from the trace without the model, differential replay compares each output, `@budget` charges the import's effects.
- **Its JSON form is an object with a field per output,** each in a tensor's JSON form (`element`, `shape`, `data`), as for any record of tensors; the application contract describes it as a record named `detector.Outputs`. The SDK generators cannot write a tensor yet, nor a dotted name; that gap, which plain tensors already had, is filed on the roadmap for both.

**Alternatives considered:**
- *A map from output name to tensor.* No new type, but `outputs["boxes"]` is an `Option` of an untyped tensor, so a misspelled name and a wrong shape are found only when the program runs.
- *Choosing one output at the call, `detector.boxes(image)`.* Short, but a program that needs two outputs runs the model twice.
- *Fields renamed to valid names (`onnx__Gemm_12`).* Works on every file, but the program's names no longer match the file's, and two names can collide.

**Across the tiers:** the backend gets every output typed from the file; the frontend sees only the fields an action chooses to return; an assistant reaches the model only through a declared action, with its budget.

## Slices

- [x] N1. `Tensor<Element, [dims]>`, `import model` for ONNX through `tract`, signature from the file, shape errors at compile time, a hash pin, trace events, replay without the model, effects and budgets, and the `local-models` feature with its refusal.
- [x] N2. Tokenizers: `import model "tokenizer.json" as tok` gives `tok.encode(text) -> Tensor<Int64, [n]>`, `tok.decode(...)` and `tok.count(text)`, so token counts are known before a call.
- [x] N3. GGUF language models through candle, as a model prompts route to, with the context length from the file. Metal on macOS.
- [x] N4. Whisper speech-to-text through candle, as a typed stream of segments, with transcripts untrusted (`Tainted`) by default.
- [x] N5. Opt-in faster backends: `onnxruntime` and `llama-cpp` features, chosen per model in `corvid.toml`. [Design](#n5-in-detail-opt-in-faster-backends)
- [x] N6. Models with several outputs: a call returns `model.Outputs`, a record with a field per output. [Design](#n6-in-detail-models-with-several-outputs)

## Not in scope

- Training (B35 and later).
- Choosing, bundling or downloading a model (owner's decision; B21 F4).
- The browser and other placements (B37).
