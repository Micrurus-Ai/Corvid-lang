# Local models in native code

Written 2026-12-03 by the Mac session, for the roadmap item "Native and WebAssembly calls of a local model, and native tensors" (item 10, Native model inference). Desktop handed the item over the same day. No grammar changes: a program that runs on the interpreter today compiles natively unchanged.

## The problem

A program that imports a model runs only on the interpreter. `native_ability` refuses the native tier for any `import model` (`crates/corvid-driver/src/native_ability.rs:348`, `NotNativeReason::ModelImport`), and code generation refuses `Tensor`, `Segment`, `model.Outputs` and `Embedding` values and all eight model call kinds (`NATIVE_TENSOR_REQUIREMENTS`, `crates/corvid-codegen-cl/src/map_support.rs:4`). That includes the hosted ones: `embed`, `speak`, `draw` and hosted `transcribe`. A prompt routed to a local GGUF language model is refused too.

The cost is that the programs where native code matters most are interpreter-only: an edge service classifying with ONNX, a desktop tool answering from a local model, a batch job embedding documents. Native code is where a model call's latency budget is tightest and its deployment simplest, with one binary and no Python.

## The design

The interpreter's model path stays the one implementation. Native code reaches it through runtime exports, as it already reaches prompts, tools and approvals, so tracing, replay, hash identity, budgets and effects are the same code on both tiers.

1. **A tensor is a runtime-owned heap object.** It follows the secret object exactly: a refcounted `corvid_typeinfo_Tensor` object (`runtime/alloc.c`) whose payload points to an `Arc<corvid_models::TensorValue>`. The final release, or a collector sweep, drops it through a `weak_fn`. Compiled code only retains, releases and passes it. The constructors (`Tensor.float32(values, shape)` and the other four), `shape()` and `to_list()` are runtime exports, so element types, shape checks and errors are the interpreter's, verbatim. At an entry boundary a tensor crosses as its public JSON form (`TensorValue::to_json` / `from_json`), as every other value does.
2. **A native binary opens its models at startup and refuses to start without them.** The driver already opens every model at check time and knows its format, backend and SHA-256. Code generation embeds that as JSON (alias, declaring module, path as written, format, backend, SHA-256), and the generated `main` registers it through `corvid_register_local_models` before the runtime is built, as `corvid_register_models` and `corvid_register_traces` already work. The runtime opens each file then and refuses to start, naming the alias and the file, if one is missing or **its SHA-256 differs from the one the program was compiled against**. That check applies even without a `hash:` pin, because native code has already been specialised to that file's signature; a different file is a different program.
   - **Where the file is found** is never guessed. On the interpreter a model path is relative to the file that imports it, but a native binary does not know where its source was. So the path is resolved against the directory that holds the binary, keeping the source's layout: a program built from `app/main.cor` that imports `models/scorer.onnx` finds `models/scorer.onnx` beside the binary, from any working directory. `corvid build` prints each model path the binary will look for, the reference states the rule, and the startup refusal names the resolved path. Resolving against the working directory was rejected because a binary's meaning would then change with where it is started.
   - **The build puts the files there.** `corvid build` (and `corvid run --target native`, which builds) places each model file beside the binary it writes, at its path from the source, as a hard link when the binary is on the same file system and as a copy otherwise, and checks the SHA-256 of what it placed. The binary and its `models/` folder are the deployable bundle; `corvid build` lists each placed file. Without this, a binary built into `target/bin` or the native cache would find no models beside it. Added 2026-12-03 while starting NL-2b.
   - **One output first.** NL-2b calls a model with one output, whose call returns a tensor. A model with several outputs returns `model.Outputs`, a record native code does not build yet; such a program is refused by name and runs on the interpreter until NL-2c builds the record.
3. **A model call is one export.** `corvid_model_call(alias, module, inputs, count)` runs `Runtime::call_model`, which emits the same `model_call` and `model_result` events and is served the same way by replay and differential replay. A model with one output returns a tensor. A model with several returns `model.Outputs` as a native record whose fields are tensors, built through the record layout every native struct uses.
4. **The other call kinds use the same pattern:**
   - tokenizers: `encode` returns a tensor, `decode` takes a tensor and returns `String`, `count` returns `Int`;
   - `embed` returns an `Embedding`, which is a tensor with its model's identity;
   - `rerank` returns `List<Ranked<T>>`, decoded through the typed-JSON plan native code already uses;
   - hosted `speak`, `draw` and `transcribe` call the same runtime functions the interpreter calls.
5. **A prompt routed to a local language model.** The runtime registers the opened GGUF model as its local adapter (`register_local_language_model`) in `build_embedded_corvid_runtime`. Prompts route exactly as they do on the interpreter, and the compile-time context and schema checks in `pipeline/local_prompts.rs` already run before code generation.
6. **The archive links models only when a program uses one.** `corvid-native-runtime` is built with the runtime's `local-models` feature. As with the interpreter in OA-1, a binary that calls no model never references those exports, so the linker leaves `tract`, `candle` and the tokenizers out, and executables that use no model do not grow. NL-1 measures this, using the same `nm` check as OA-1.

## Building with model engines

Added 2026-12-03 while starting NL-2. A native binary runs a model with the engines its runtime archive holds, so the archive must hold the engines the compiler holds:

- **The same features, end to end.** `corvid-native-runtime` has the features `local-models`, `onnxruntime`, `metal` and `llama-cpp`. The driver's features of those names turn on the code generator's, which turn on the archive crate's. A compiler built with `--features corvid-cli/local-models` therefore links an archive built with it.
- **The stamp covers the engines.** The archive's stamp is taken over its sources and the features it is compiled with (`closure_stamp_with_features`). An archive built with other engines is stale: in the development target directory it is rebuilt, and anywhere else it is refused by name, by the stamp check that already guards sources. Nothing links a runtime that cannot run the program's model.
- **One list.** The archive crate lists the features it was compiled with (`ENGINE_FEATURES`), and the code generator rebuilds a stale archive with exactly that list. With Cargo's feature unification, the code generator's own flags and the archive crate's could disagree; the archive crate's list is the one its stamp names.
- **Releases** build the archive with the engines they build the CLI with (`local-models` and `onnxruntime`, plus `metal` on macOS), in `release.yml` and `build_linux_release.sh`. A source install builds both without engines, so they agree too.
- **Size.** Executables that call no model do not grow, because the linker takes only the archive members a program references (see OA-1).

## What stays refused, and why

- **A local `transcribe`.** It returns `Stream<Segment>`, and native code has no streams yet (`lowering/agent.rs:426`, "Stream lowering is not yet implemented"). It stays refused by name until native streams land. The roadmap gets a `- [ ]` item placed after native streams, saying so.
- **WebAssembly.** Running a model in a browser or at the edge is the placement decision B37 that the native-model-inference proposal deferred: in the page through ONNX Runtime Web, on a server the page calls, or not at all. That choice belongs to the owner, as model bundling does. The wasm target keeps refusing model calls with the B37 message. When B37 is decided, the host-import shape this proposal uses natively (one `models.<alias>` import taking and returning tensors as public JSON) is the starting point.

## Alternatives considered

- **Tensors as slot-map handles (the grounded-value pattern).** They are cheap to pass, but a handle is a `u64` with no refcount, so a tensor kept in a list or a record would need manual release, and a forgotten handle leaks for the life of the process. The secret object is refcounted and collected like every other heap value.
- **Tensors as native-laid-out arrays, with element data in compiled memory.** Element access would be faster, but every model call would copy into and out of `tract` or `candle`, and shape checking, element conversion and JSON would all need a second implementation in code generation. That is the duplication the "single source of truth" rule forbids. Element-level native arithmetic is the separate roadmap item "Tensors with checked shapes" (B34), and this design does not block it.
- **Re-opening the model on every call.** It needs no registry, but it reloads weights per call, which is seconds for a GGUF model.
- **Checking the file's hash only when the source pins it.** That matches the interpreter, but a native binary is specialised to the file's signature at compile time, so a silently swapped file could fail deep inside a call instead of at startup.

## Across the tiers

- **Backend:** an inference service or batch job ships as one native binary that refuses to start with the wrong weights, with no Python and no interpreter.
- **Frontend:** nothing changes for pages. A tensor or `model.Outputs` crosses a route in the public JSON form the SDKs already read (Swift, Kotlin, Python and TypeScript since 2026-12-03).
- **AI:** an assistant reaches a model only through a declared action, as before. In a native build its call carries the same trace, budget and replay as on the interpreter, so an assistant's use of a local model is auditable identically on both tiers.

## Slices

- [x] NL-1 (2026-12-03). Native tensors: the heap object and typeinfo, the constructor and method exports, crossing entry boundaries as JSON, `native_ability` allowing a program with tensors but no model call, and the size check. Tests: tensor round trips and refusals match the interpreter (parity), and a binary that uses no tensor gains no `tract` symbols.
- [x] NL-2a (2026-12-03). The archive holds the compiler's model engines, stamped with them ([above](#building-with-model-engines)).
- [x] NL-2b (2026-12-03). Native model calls for a model with one output: models placed beside the binary, registered and opened at startup with the SHA-256 refusal, `corvid_model_call`, and trace and replay parity with the interpreter.
- [x] NL-2c (2026-12-03). `model.Outputs` records natively, for a model with several outputs. With it, a native-tier replay test of a model call: the native trace replayed without the weights, as `replay_native.rs` replays prompts. Tests: a native run, its trace, replay without the weights, a wrong file refused at startup by name, and a missing file refused with its resolved path.
- [x] NL-3a (2026-12-03). Tokenizers natively: `encode`, `decode` and `count` through the runtime's tokenizer path, the tokenizer opened beside the binary by the one opener the driver uses (`LoadedModel::open`).
- [x] NL-3b (2026-12-03). `embed` natively, on a hosted model the program declares or a local folder its own file imports: an `Embedding` is the runtime's tensor object, the local model is registered at startup, and a model folder is placed beside the binary file by file.
- [x] NL-3c (2026-12-03). Hosted `speak` and `draw` natively, through `Runtime::speak` and `Runtime::draw`, answering native `Bytes`. Hosted `transcribe` returns a `Stream<Segment>` and waits on native streams with the local one.
- [ ] NL-3d. `rerank` natively: a `Ranked` record per item type, and the item text function applied in compiled code before the runtime scores the texts. Waits on native search results: `Ranked` comes from a table search, and tables run on the interpreter until they compile natively (B09 P6).
- [x] NL-4 (2026-12-03). Prompts routed to a local GGUF model natively, with the local adapter registered at startup. A test compares answers and traces with the interpreter.
- Filed on the roadmap rather than sliced here: a local `transcribe` once native streams exist, and WebAssembly once B37 is decided.

## Not in scope

- Element-wise tensor arithmetic in compiled code (B34).
- Choosing, bundling or downloading a model (owner's decision; B21 F4).
- The browser and edge placement of models (B37).
