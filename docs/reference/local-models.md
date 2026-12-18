# Local models: `import model`, `Tensor` and local language models

A Corvid program runs a model file in-process, with no Python and no network. The model's inputs and outputs are typed from the file, so a tensor of the wrong shape is a compile error. Every call is traced with the file's identity, so a replay answers it without loading the model.

The example checks use model declarations with the input and output types shown here. To run an example, supply the model it imports and replace any shortened hash with the full hash of your file.

```corvid-fragment
import model "models/scorer.onnx" hash:sha256:"9f2c…" as scorer effects: local_inference

effect local_inference:
    latency_ms: 40

agent score(values: List<Float>) -> List<Float>:
    features = Tensor.float32(values, [1, 8])
    return scorer(features).to_list()
```

## Importing a model

`import model "<file>" as <name>` opens the file when the program is checked. The path is relative to the file that imports it. Its kind comes from its name:

| File | What it is |
| --- | --- |
| `*.onnx` | An ONNX model, called with tensors. |
| `tokenizer.json`, `*.tokenizer.json` | A Hugging Face tokenizer, used through `encode`, `decode` and `count` ([below](#using-a-tokenizer)). |
| `*.gguf` | A language model, which prompts route to ([below](#answering-prompts-with-a-local-language-model)). |

- **`as <name>`** is required: it is the name the program calls the model by. A `use` list is refused, since a model has no declarations to lift.
- **`hash:sha256:"<64 hex digits>"`** pins the file. A file whose SHA-256 differs is refused (`E0340`), so a changed model is never used by accident.
- **`effects:`** declares what a call costs, as for a Python import. `@budget` charges each call those effects, so a budget covers local inference.
- **Nothing is exposed by an import.** Importing a model never publishes an endpoint, never serves the file, and never offers anything to an assistant. Only a declared action or route exposes anything, under its own policy.

A file that is missing, is not a model Corvid reads, or is invalid is refused at the import (`E0339`).

## Tensors

`Tensor<Element, [dims]>` is a tensor type.

- **`Element`** is `Float32`, `Float64`, `Int64`, `Int32` or `Bool`, the types model files declare. Anything else is `E0241`.
- **Each dimension** is a size (`8`) or a name the type leaves open (`batch`). `Tensor<Float32, []>` is a scalar.

A tensor is built by a constructor that names its element, so narrowing a `Float` to `Float32` is written, never inferred:

| Constructor | Takes |
| --- | --- |
| `Tensor.float32(values, shape)`, `Tensor.float64(values, shape)` | `List<Float>` |
| `Tensor.int64(values, shape)` | `List<Int>` |
| `Tensor.int32(values, shape)` | `List<Int>`; a value beyond `Int32` is refused, never wrapped |
| `Tensor.bool(values, shape)` | `List<Bool>` |

- The shape is written as a list. Its integer literals are fixed sizes in the type; any other size is open, checked when the call runs.
- The number of values must match the shape.
- `tensor.shape()` gives the sizes as `List<Int>`.
- `tensor.to_list()` gives the elements in order, as `Float`, `Int` or `Bool`.

**Native builds** hold tensors too. The constructors, `shape()`, `to_list()`, `==`, a record or list holding a tensor, its JSON form and a printed tensor result are the interpreter's code, run by the native runtime, so both tiers give the same answers and stop with the same messages. A tensor cannot be an entry agent's command-line argument on either tier; build it inside the program. Native builds call models too ([below](#calling-a-model-natively)).

In JSON, in traces and in the application contract, a tensor is `{"element", "shape", "data"}`. `Int64` elements are decimal strings, because a JavaScript reader's `JSON.parse` rounds an integer beyond 2^53. The contract describes a tensor's type as its element and ordered dimensions, a named dimension kept by name, so a form or a camera can check a tensor it prepared before sending it.

## Calling a model

A call takes one tensor per input the file declares, in the file's order, and returns its output tensor. Checking happens in two places, below.

**A model with several outputs** returns one record, `scorer.Outputs`, with a field per output, named and typed as the file declares them. The model runs once:

```corvid-fragment
import model "models/detector.onnx" as detector effects: local_inference

agent boxes(image: Tensor<Float32, [1, 3, 640, 640]>) -> Tensor<Float32, [n, 4]>:
    found = detector(image)
    return found.boxes
```

- `detector.Outputs` is a type a function can take or return. It belongs to its model: another model's outputs are another type, even with the same fields.
- `to_json()` writes it as an object with a field per output, each in a tensor's JSON form.
- An output whose name in the file is not a plain Corvid name, such as `onnx::Gemm_12`, `output.1` or a keyword, is named on the import, one line per output:

```corvid-fragment
  import model "models/detector.onnx" as detector effects: local_inference:
      output "onnx::Gemm_12" as boxes
      output "output.1" as scores
  ```

  The field is then `found.boxes`, in the record, its `to_json()`, the contract and the SDKs. An output with a plain name keeps it with no line, and may be renamed with one too (`output "last_hidden_state" as hidden`). An output that is not a plain name and has no line is refused when the program is checked (`E0243`), naming the line to write. So is a line that cannot name an output: a name the file does not have (the error lists the file's outputs), two lines for one output, two outputs given one field name, and a line on a model with one output, whose call returns the tensor itself, or on a model not called with tensors.
- A trace records a model's outputs in the file's order, not by name, so renaming a field leaves recorded runs replayable.

**When the program is checked** (`E0242`), where the sizes are known:
- the element type, the rank and every fixed size must match;
- an input's named dimension, such as `batch`, must have one size across all the inputs of the call.

**When the call runs**, for any size known only then:
- the same rules are checked again, before the model sees the input;
- an input that does not fit is refused by name.

Each call is traced as `model_call` (the model's name, format and SHA-256, and its inputs) and `model_result` (its outputs and the measured latency). Replaying the trace serves the recorded outputs without building the model. A changed input, or a changed file that would answer the same, diverges instead of being served the old answer.

### Calling a model natively

A native build (`corvid build`, or `corvid run` choosing the native tier) calls a tensor model through the runtime's own model path, so its inputs are checked, its call is traced, and replay serves it exactly as on the interpreter.

- **The binary carries its models beside it.** `corvid build` places each model the program imports at its path from the source, beside the binary: `target/bin/main` finds `models/scorer.onnx` at `target/bin/models/scorer.onnx`. The file is hard-linked when it can be, so large weights are not copied. The binary and its `models/` folder are what you deploy, and the binary runs from any working directory.
- **Tokenizers too.** `tok.encode(text)`, `tok.decode(ids)` and `tok.count(text)` run natively, placed beside the binary and checked at startup as a model is.
- **Several outputs are its `Outputs` record.** `detector.Outputs` is a native record with a field per output, so fields, function arguments, `==` and `to_json()` behave as on the interpreter.
- **It refuses to start with the wrong file.** At startup the binary opens each model and checks its SHA-256 against the file it was compiled against. A missing file, or any other file, stops it before it runs, naming the model and the path.
- **On the backend `corvid.toml` chooses.** `corvid build` copies the project's `corvid.toml` beside the binary, and at startup the binary opens each model on the backend it chooses (`[models.backends]`, [below](#choosing-a-faster-backend)), through the opener the checker uses, with `library` relative to that `corvid.toml`. An operator can point a deployed binary at the machine's own ONNX Runtime library by editing it. A choice the binary cannot honor (a backend it was not built with, a library that is not there) stops it before it runs, with the checker's message, never a silent fall-back to another engine, since a model on another backend can round differently.

## Using a tokenizer

```corvid-fragment
import model "models/tokenizer.json" as tok

agent fits(question: String) -> Bool:
    return tok.count(question) <= 512
```

| Call | Gives |
| --- | --- |
| `tok.encode(text)` | `Tensor<Int64, [tokens]>`, the ids with the tokenizer's special tokens, as a model takes them |
| `tok.decode(ids)` | `String`, special tokens left out; `ids` is one sequence, a `Tensor<Int64, [n]>` or `Tensor<Int32, [n]>` |
| `tok.count(text)` | `Int`, the number of tokens, special tokens included |

- **`decode` takes one sequence.** A tensor of any other rank is refused (`E0242`); decode a batch a row at a time.
- **Nothing else is called on a tokenizer.** Calling the tokenizer itself, or another name on it, is refused (`E0243`) naming the three. A model has none of them: it is called with its inputs.
- **Traced and replayed like a model call.** Each operation is a `model_call` and `model_result` named `tok.encode`, `tok.decode` or `tok.count`, with the file's SHA-256. A replay serves the recorded answer, so a run that branches on a count takes the same branch. A changed input or a changed file diverges.
- **`@budget`** charges each operation the import's `effects:`.

## Answering prompts with a local language model

```corvid-fragment
import model "models/qwen2.5-0.5b-instruct-q4_k_m.gguf" as local_chat effects: local_inference

effect local_inference:
    cost: $0.00

prompt summarize(review: String) -> String:
    route:
        _ -> local_chat
    "Summarize this review in one sentence: {review}"
```

A GGUF import is a model prompts route to, by the name it is imported as. It works wherever a declared `model` does: in a `route:` arm, a `progressive:` stage, `rollout`, an ensemble or `escalate_to`, and as `CORVID_MODEL=local_chat`. It runs in-process, with no network: on the GPU through Metal on a Mac whose `corvid` is built with it (the macOS release is), otherwise on the CPU.

- **Everything comes from the file the hash pins:**
  - *Architectures:* Llama (2, 3 and the others llama.cpp writes as `llama`), Qwen2 and Qwen3. Any other is refused at the import (`E0339`).
  - *The context length.*
  - *The tokenizer:* byte-level BPE files with the `qwen2` or `llama-bpe` pre-tokenizer, as Qwen2, Qwen2.5, Qwen3 and Llama 3 ship, and SentencePiece files (`tokenizer.ggml.model = "llama"`), as Llama 2, Mistral and Gemma ship, built the way Hugging Face builds the model's own `tokenizer.json`: pieces merged in the order of their scores, a space written as `▁`, and any character the vocabulary lacks as its UTF-8 bytes. Each gives the same tokens as the model's own `tokenizer.json`. A SentencePiece file whose pieces all have the same score carries no merge order and is refused, as are other tokenizers and pre-tokenizers, never tokenized by a guess.
  - *The chat template:* the prompt is one user message inside the file's template, after any conversation history.
- **The answer** stops at the model's end token, when the context is full, or at the prompt's `with max_tokens N`. With no `temperature`, the most likely token is always chosen, so the same prompt gets the same answer.
- **A typed answer cannot be malformed.** A prompt that returns a type, such as `-> Review`, is answered with JSON generated held to the type's reply schema, the one hosted providers are sent. At each step the model may only choose tokens that keep the answer a valid start of a `Review`, and it stops when the value is complete. So it parses and fits the type every time, with no repair attempt; refinements (`Int where it >= 1`) are still checked when it is decoded, as for any model. The prompt is followed by one line, "Answer with JSON of this shape:" and the schema, so the model's own choices agree with the constraint.
  - A schema the constraint cannot hold exactly is refused when the program is checked (`E0244`), never sent unconstrained.
  - An `Int` is held to its 64 bits, every value from the lowest to the highest, and a stated range is kept exactly, also past 2^53.
  - An answer that cannot finish its value within the context or `max_tokens` fails (`LocalModelFailed`), never a value cut short.
- **A stream of text streams; a stream of a type answers whole.** `Stream<String>` yields text as it is generated. `Stream<Review>` is answered as a hosted model answers it: one `Review`, generated held to its shape, as the stream's one value. A stream that yields each value as it is completed is planned, for hosted and local models alike.
- **A prompt that cannot fit is refused before it runs.** If a prompt's own words, inside the chat template, with the shape line a typed answer adds, already fill the context, that is `E0244` when the program is checked. A prompt that overflows only with its arguments fails when it runs, before anything is generated.
- **Same as any model:**
  - `@budget` charges each call the import's `effects:`;
  - every call is traced as an `llm_call` under the import's name;
  - a replay answers without reading the weights;
  - recorded answers, when `[models] answers = "recorded"` chooses them, answer before the local model, as they do before any model.
- **The weights** are read on the first answer and kept. One answer is generated at a time.
- **The trace says what answered:** each answer's `llm_result` records `engine` (`candle` or `llama-cpp`) and `device` (`cpu` or `metal`).
- **GPU and CPU can answer differently.** Their arithmetic rounds differently, so even a greedy answer can change between them. A Mac whose GPU Metal cannot open, such as a virtual machine without one, answers on the CPU. A replay always gives back the recorded answer.
- **Calling it is refused:** a language model is routed to, never called (`E0243`).
- **Each file's models are its own.** A module that imports a GGUF model as `local_chat` routes its prompts to that model, even when another file of the program imports a different one as `local_chat`. Each is checked against its own file's model and answered by it, so a team names its models without knowing the rest of the program's. The trace names the alias alone, as for any model. (An embedding model is different: its name is part of the `Embedding<minilm>` type every module shares, so it is one name across the program.)

## Transcribing speech

```corvid-fragment
import model "models/whisper-base" hash:sha256:"…" as listen effects: local_inference

type VoiceNote:
    audio: Upload<Audio>

agent notes_from(note: VoiceNote) -> List<String>:
    said: List<String> = []
    for segment in listen.transcribe(note.audio):
        said.append(trusted(segment.text))
    return said
```

A Whisper model is a Hugging Face model folder: `config.json` (with `"model_type": "whisper"`), `tokenizer.json` and `model.safetensors`, as every published Whisper checkpoint ships. Import the folder.
- **The hash pin** covers the whole folder: the SHA-256 of a manifest listing each of the three files with its own SHA-256, in name order. A change to any one of them is `E0340`.
- **`listen.transcribe(audio)`** takes the recording, an `Upload<Audio>` or `Bytes`, and returns `Stream<Segment>`. Each 30-second window is decoded as it is reached, and its segments are yielded then, so a loop sees the first words before the recording is finished. A loop that stops early stops the decoding.
- **Audio:** WAV, MP3, FLAC and Ogg Vorbis, mixed to mono and resampled to 16 kHz. Anything else, a damaged frame, or a recording shorter than it declares, fails the call by name, never heard in part.
- **`Segment`** is a compiler-known record: `start: Duration` and `end: Duration`, where the words lie in the recording, and `text: Tainted<String>`. A transcript is what someone said, which may be an instruction meant for an assistant, so its words reach a prompt, a tool or an action as plain text only through an explicit `trusted(segment.text)`.
- **Decoding** is greedy, under Whisper's timestamp rules, so the same audio gets the same transcript on the same device. A multilingual model detects the language; an English-only (`.en`) model is English. A window heard as silence gives no segment.
- **Same as any model:** `@budget` charges each call the import's `effects:`. The call is traced as a `model_call` named `listen.transcribe`, with the model's SHA-256 and the audio's SHA-256 and length, never the audio. Its segments are traced when the stream ends, or the segments read so far when the loop stops. A replay serves the recorded segments without reading the weights, also when the loop makes model calls of its own; other audio, or a changed model, diverges. Differential replay transcribes again and reports segments that differ; mutation replay serves edited ones.
- **One shape everywhere:** a program that uses `Segment` lists it in its application contract as a record whose `text` is `Tainted<String>`, so the TypeScript, Python, Swift and Kotlin clients and the OpenAPI document all describe it, and a page shows its words as a machine transcript. Its public JSON is `{"end": "PT2.54S", "start": "PT1S", "text": "…"}`, the times as their exact ISO duration text. `segment.to_json()` is `Tainted<String>`, like the words in it. An `Upload<Audio>` accepts every format `transcribe` decodes.
- **Any other use is refused:** calling the model, or any name but `transcribe` on it, is `E0243`.

### Transcribing with a hosted model

The same program can send the recording to a provider instead, by declaring the model it uses:

```corvid-fragment
effect transcription_call:
    cost: $0.006

model scribe:
    provider: openai
    name: "whisper-1"
    transcribes: true
    effects: transcription_call

agent notes_from(note: VoiceNote) -> List<String>:
    said: List<String> = []
    for segment in scribe.transcribe(note.audio):
        said.append(trusted(segment.text))
    return said
```

- **The same `Stream<Segment>`.** Switching between a local Whisper folder and a hosted model changes the declaration, not the loop. A segment's `text` is `Tainted<String>` either way.
- **Declared, never guessed.** `transcribes: true` gives the model `transcribe(audio)`; it is `true` or `false`. A model has only the methods it declares, so `transcribe` on an embedding model, or `embed` on a transcription model, is `E0243` naming what the model does have. A model without `effects:` cannot be called, because what a call costs is unknown.
- **Times come from the provider.** Corvid asks OpenAI for each segment's start and end. An answer without segment times is refused by name rather than turned into one segment with made-up times, so use a model that reports them, such as `whisper-1`.
- **The recording is checked before it is sent.** Corvid reads the format from the bytes, WAV, MP3, Ogg or FLAC, the formats an `Upload<Audio>` accepts. Anything else fails the call by name, and nothing is sent.
- **Recorded as a local transcript is.** The trace has a `model_call` named `scribe.transcribe` with the model's identity, its provider and id hashed, and the recording's SHA-256 and length, never the audio. A replay serves the recorded segments, or the recorded failure, without calling the provider. `@budget` charges each call the model's effects.
- **The key** is `OPENAI_API_KEY`; without it a call fails naming the key.

Narrowed for now: OpenAI is the one provider, the whole transcript arrives at once rather than segment by segment, and native builds refuse a hosted transcription by name.

### Speaking with a hosted model

```corvid
effect speech_call:
    cost: $0.015

model narrator:
    provider: openai
    name: "gpt-4o-mini-tts"
    speaks: mp3
    voice: "alloy"
    effects: speech_call

agent read_aloud(text: String) -> Bytes:
    return narrator.speak(text)
```

- **`speaks:` names the format** the model gives, `mp3`, `wav` or `flac`, as `embeds:` names a dimension. Each is a format an `Upload<Audio>` accepts, so speech a program makes can be sent back in, to a transcription model too. Any other name is refused.
- **The voice is declared.** A model that `speaks:` must say `voice:`; the provider never picks one.
- **The answer is held to the format.** The audio is checked before the program sees it: a provider answering WAV for `speaks: mp3`, or something that is not audio, fails the call by name.
- **Same as every model call.** The trace has a `model_call` named `narrator.speak` with the text and the model's identity (its provider, id, voice and format hashed, since each changes what is heard), then the audio with its media type and SHA-256. A replay gives back the recorded audio without calling the provider. `@budget` charges each call the model's effects. A model has only the methods it declares.
- **A transcript's words may be spoken.** `narrator.speak(segment.text)` needs no `trusted(...)`, because reading words aloud is not acting on them.

**Serving it to a page.** A route that answers `-> audio <format>` sends the raw bytes with the format's media type, so an `<audio>` element can play a GET route directly, or a page can keep the `Blob` a POST returns:

```corvid-fragment
route POST "/notes/read" body Note -> audio mp3 requires authenticated:
    return narrator.speak(body.text)
```

The route's format must be the model's: `speaks: wav` behind `-> audio mp3` is a compile error (`E0259`), and bytes of any other format are refused when the route answers, never sent. The application contract names the exact media type (`audio/mpeg`).

Narrowed for now: OpenAI is the one provider. Native builds speak too, through the same runtime call, traced and replayed alike.

### Drawing with a hosted model

```corvid
effect image_call:
    cost: $0.04

model painter:
    provider: openai
    name: "gpt-image-1"
    draws: png
    size: "1024x1024"
    quality: low
    effects: image_call

agent picture(idea: String) -> Bytes:
    return painter.draw(idea)
```

- **`draws:` names the format**, `png`, `jpeg` or `webp`, each one an `Upload<Image>` accepts. **`size:`** is required, as width by height, and so is **`quality:`**, the provider's quality setting (`low`, `medium` or `high` for `gpt-image-1`): it sets what each drawing costs, so the provider's default is never used silently.
- **The answer is held to the format** before the program sees it: a provider answering JPEG for `draws: png`, or something that is not an image, fails the call by name. A provider that answers with a link instead of the image is refused too, so the program always holds the picture itself.
- **A prompt instructs a model**, so text someone else wrote, such as a transcript's words, reaches `draw` only through `trusted(...)`, as it reaches any prompt.
- **Same as every model call.** Traced as `painter.draw` with the prompt and the model's identity (its provider, id, size and format hashed), then the image with its media type and SHA-256; a replay gives back the recorded image without calling the provider; `@budget` charges each call the model's effects.

A route serves the image to a page as `-> image <format>`, raw with its media type, held to the model's `draws:` format as speech is.

Narrowed for now: OpenAI is the one provider and one image per call. Native builds draw too, through the same runtime call, traced and replayed alike.

## Embedding with a local model

```corvid-fragment
import model "models/all-MiniLM-L6-v2" hash:sha256:"…" as minilm effects: local_inference

table Passage:
    key id: String
    text: String
    meaning: Embedding<minilm>

agent remember(id: String, text: String) -> Result<Passage, Conflict<Passage>>:
    return Passage.insert(Passage(id, text, minilm.embed(text)))
```

A sentence-transformers model makes embeddings in-process: no key, no bill, and no text leaving the machine. With a local reranker, a program embeds, searches and reranks with no provider at all.

- **The import is a sentence-transformers folder**, as published: `modules.json` (naming a pooling module), `config.json`, `tokenizer.json`, `1_Pooling/config.json` and the ONNX model (`model.onnx` or `onnx/model.onnx`), with `sentence_bert_config.json` when the export has it. The hash pin covers those files.
- **`Embedding<minilm>` is as long as the folder says** (`word_embedding_dimension`); the source does not repeat it, and every vector is checked against it.
- **Pooling is the folder's,** as the model was trained: the mean of the token vectors under the attention mask, or the first token's, normalized when `modules.json` lists `Normalize`. Any other pooling is refused when the program is checked.
- **A text longer than the model reads is refused,** naming both lengths and pointing to `text.chunks(size)`; it is never cut, because half a text's embedding means something else.
- **Its identity is the folder's files:** the same files give the same identity on every machine, so vectors stored by one are searchable on another, and a changed folder's vectors are refused as another model's.
- **Everything after `embed` is an embedding's:** table columns, `nearest`, `searched approximately` on PostgreSQL, trace and replay (a replay serves the recorded vector without running the model), and `@budget` charging the import's effects.
- **One name across the program.** Two modules may not import embedding models under the same name, since vectors are known by it (`E0339`).

Narrowed for now: CPU only, through tract. Native builds embed too, with the model folder placed beside the binary.

## Reranking search results

```corvid-fragment
import model "models/ms-marco-MiniLM-L-6-v2" hash:sha256:"…" as ranker effects: local_inference

agent best(question: String) -> List<Grounded<Ranked<Chunk>>>:
    found = Chunk.nearest(c -> c.meaning, text_small.embed(question)).take(50)
    return ranker.rerank(question, found, c -> c.text)
```

A reranker is a cross-encoder: it reads the question and a passage together and scores how well the passage answers it, which ranks better than comparing embeddings, at the cost of running once per passage. A common pattern is the one above: a fast `nearest` search for candidates, then a rerank of those.

- **The import is a model folder** as a sentence-transformers cross-encoder is exported: `config.json` naming a `...ForSequenceClassification` architecture with one label, `tokenizer.json`, and the ONNX model as `model.onnx` or `onnx/model.onnx`. The hash pin covers the three files, as for a Whisper folder.
- **`ranker.rerank(query, items, item -> text)`** scores each item's text, read by the function, and returns the items best first. Any typed record can be reranked; the function says which text to score.
- **Search results keep what they carry.** Items that are `Ranked<T>` or `Grounded<Ranked<T>>`, as `nearest` returns, come back as the same type with the reranker's score in place of the search's, and a grounded result keeps its sources, so a prompt can still be required to cite it. Any other item becomes `Ranked<T>`. A reranker's scores are on its own scale, not the search's -1 to 1.
- **Equal scores keep the items' order**, so a run and its replay order alike.
- **Long passages are cut, queries never are.** Each pair is cut to the model's length by trimming the passage; a query too long to leave room fails the call by name.
- **Same as any model:** `@budget` charges each call the import's `effects:`. The call is traced as a `model_call` named `ranker.rerank`, with the folder's SHA-256, the query and the texts, and a replay serves the recorded scores without running the model.
- **Any other use is refused:** calling the model, or any name but `rerank` on it, is `E0243`.

Narrowed for now: the model runs on the CPU through tract, and native builds refuse `rerank` by name. Hosted rerankers (Cohere and others) are later; they need a provider account.

## Choosing a faster backend

Every model runs on a pure-Rust backend unless `corvid.toml` names another for it, by the name the program imports it as:

```toml
[models.backends]
scorer = "onnxruntime"

[models.onnxruntime]
library = "/opt/onnxruntime/lib/libonnxruntime.so"
```

- **ONNX Runtime** runs ONNX models, with the full operator set. Every release of `corvid` includes it (a source build needs `--features onnxruntime`), and it needs the library, version 1.17 or newer, which you install: Microsoft's release or the `onnxruntime` Python wheel both hold it. `library` is absolute or relative to `corvid.toml`. Corvid loads exactly that file, searches nowhere else and downloads nothing.
- **Chosen, never guessed.** A model with no entry runs on `tract`. An entry naming a model the program does not import, a backend Corvid does not know, a backend for a model that is not ONNX, a missing `library`, or a file that does not exist is an error when the program is checked (`E0339`). A misspelled table, such as `[models.backend]`, makes `corvid.toml` unreadable (`E0245`), never ignored. A `corvid` built without the backend refuses it by name.
- **Loaded before the program starts.** A library that cannot be loaded stops the run before anything happens. One program loads one library.
- **The same program.** The signature is still read from the file when the program is checked, and the hash pin, effects, budgets and replay are unchanged. Each `model_call` in the trace records `backend: "onnxruntime"`, because two engines can round differently; a replay serves the recorded answer without loading the library.
- **Execution providers:** `[models.onnxruntime] providers = ["coreml", "cpu"]` runs on Apple's Neural Engine and GPU, `["cuda", "cpu"]` on an NVIDIA GPU, in priority order; left out, the CPU. ONNX Runtime runs each part of a model on the first provider that supports it, so the CPU runs what an accelerator cannot. An unknown or repeated name, or an empty list, is `E0339` when the program is checked; a provider the library was built without stops the program before it starts (CUDA needs Microsoft's GPU build), never skipped. The trace names the providers: `backend: "onnxruntime[coreml,cpu]"`. An accelerator can round differently from the CPU.
- **llama.cpp** runs GGUF language models: `[models.backends] local_chat = "llama-cpp"`, in a `corvid` built with `--features llama-cpp` (it compiles llama.cpp with CMake, so it needs a C++ toolchain). Releases do not include it yet: it is to be built and tested on every release target first, and until then a project that names `llama-cpp` is refused by name in a release build, while `candle` gives the same answers. Only the forward pass is llama.cpp's: Corvid still tokenizes the prompt, applies the chat template, samples each token and holds a typed answer to its type, so token counts, seeds and constraints are the same as on `candle`. The model runs on the GPU only in a `corvid` built with `metal`. A file whose vocabulary llama.cpp reads differently is refused. A short greedy answer is token for token candle's; over a long one the two can part where two tokens are nearly tied.

## Building Corvid with local models

The model backends are pure Rust, with no C++ and no download at build time:
- `tract` runs ONNX models;
- `tokenizers` reads tokenizers;
- `candle` runs GGUF language models, with `minijinja` for their chat templates, and Whisper models, with `symphonia` and `rubato` decoding their audio. Its `metal` feature, on `corvid-cli` as `--features metal`, runs them on a Mac's GPU.

They are the `local-models` feature of `corvid-cli`. Releases turn it on. A `corvid` built without it refuses a model import by name, saying how to get one with it, and never runs the model another way.

## Not yet, refused by name

- A model output whose name is not a plain Corvid name (`E0243`). Planned: a clause on the import that names it.
- Some model calls in native code. Native builds call a tensor model that the program's own file imports, on the built-in engine, with one output or several (see "Calling a model natively" below). Native builds also encode, decode and count with a tokenizer, and `embed` with a hosted embedding model the program declares or a local one its own file imports. Native builds also `speak` and `draw` with a hosted model the program declares. Still on the interpreter, each refused by name: a model imported by another module, a model on a backend `corvid.toml` chooses, `rerank`, `transcribe`, local or hosted, which waits on native streams, and model calls from a native library. A prompt routed to a local GGUF model answers natively too, through an unconditional `route: _ -> model`. WebAssembly waits on where a browser app runs its models (declared placement of model work, on the [backend and AI roadmap](../backend-ai-roadmap.md)). [Native local models](../proposals/native-local-models.md).

[Proposal](../proposals/native-model-inference.md).

## Models a module imports, in a native build

A model an imported module imports runs in a native build too. `corvid build` places it beside the binary under the module's directory from the program's root: a module `lib/scoring.cor` importing `models/minilm.onnx` has it placed at `lib/models/minilm.onnx`, and one importing `../models/minilm.onnx` shares the program's `models/` folder. Two modules may each import a different file under the same name. The binary finds each model by the module's path from the program's root, so it holds no path of the machine it was built on. A module outside the program's directory cannot have its model placed beside the binary, so a native build of a program calling it is refused, naming the reason; move the module under the program's directory, or run the program on the interpreter.

## In a compiled library

A library built with `corvid build --target=cdylib` or `--target=staticlib` runs the models it imports, as a binary does. The build places each model beside the library, at its path from the source, and the library opens and hash-checks it there at its first call, wherever the host runs from. A model that is missing or is not the file the library was built against is refused on each call as `CORVID_CALL_RUNTIME_ERROR`, naming the model and the path; once the host places the right file, the next call runs. A call the model refuses (an input of the wrong shape, for one) returns the model's message as the call's status, and the host keeps running. A static library opens its models beside the program that links it. See [the exported ABI](exported-abi.md#when-a-call-fails).

