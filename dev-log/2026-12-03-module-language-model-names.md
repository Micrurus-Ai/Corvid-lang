# 2026-12-03: Each file's language models are its own

**What changed.** Two files of one program may each import a GGUF language model as `local_chat`. Each file's prompts are answered by its own model, so a module's team names its models without knowing the names the rest of the program uses. Before, the second import was refused (`E0339`), because the runtime found a local model by its name alone.

**How.**
- **The request.** `LlmRequest` and `LlmRequestRef` carry `declared_in`, the module that declares the prompt (`None` for the program's own file). It is filled from the prompt's `IrPrompt::declared_in` on every interpreter path: plain, routed, streamed, streamed items, ensemble and voting.
- **The adapter.** `LlmAdapter::imported_by` names the module whose prompts a module-imported model answers. `LocalLanguageModel` is registered with its import's `declared_in`.
- **The registry.** It keeps a model per (name, module), and dispatch, streaming and batch answer a prompt only with its own module's model.
- **What doesn't change.**
  - Every other adapter answers every module, as before.
  - The trace names the alias alone, so recordings and replays are unchanged.
  - Lookups with no prompt, such as a price or an adapter name, take the first local model of the name; every local model of one name has the same provider (none) and adapter name.
- **`E0339` stays for embedding models.** An embedding model's name is part of the `Embedding<minilm>` type that every module shares, so vectors under one name must come from one model.

**Proof:** `two_files_may_each_import_a_language_model_under_one_name` imports two model files under one alias, one in each file. It runs a prompt from each file separately. Only the importing file's model reads its weights, and both calls are traced as `local_chat`.

**Three tiers:** backend and AI only. A module with its own model, such as a support module with a small local model, composes into a larger application without renaming anything.
