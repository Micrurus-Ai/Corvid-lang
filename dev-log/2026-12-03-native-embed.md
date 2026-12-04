### Native builds embed text (NL-3b)

`model.embed(text)` ran only on the interpreter. Now it runs natively, for a hosted embedding model the program declares and for a local sentence-transformers folder its own file imports. [Proposal](../docs/proposals/native-local-models.md).

**Now:**
- **An `Embedding` is the runtime's tensor object** in native code, as it is a tensor on the interpreter. Ownership, slots, typeinfo, `==` and the printed result treat it as a `Tensor`, and `values()` is the tensor's `to_list()`. It still has no public JSON form, on either tier.
- **The call.** `corvid_embed(model, text)` runs `Runtime::embed`, the interpreter's path, so tracing, replay and the model's identity are one implementation. Hosted embedding models were already registered in native binaries from the program's model declarations. A local folder is now registered at startup from the opened-model registry (`register_opened_embedders`).
- **Folders.** The build places a model folder beside the binary file by file, each hard-linked where it can be. It checks what it placed by opening it with the opener the binary uses, because a folder's identity covers its whole contents.
- **`native_ability`** accepts `embed` and a local embedding model the program's own file imports.

**Proof:** `a_native_build_embeds_with_a_local_model` (engines on): the model folder is placed beside the binary, and the binary's vector values and `==` results equal the interpreter's (`…|true|false`). The local-embedding (6), tokenizer (8), model-import and model-output tests, the codegen library tests (63), the native-ability tests (44) and a clean workspace check also pass.
