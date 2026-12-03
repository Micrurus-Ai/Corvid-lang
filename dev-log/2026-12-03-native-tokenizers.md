### Native builds use tokenizers (NL-3a)

A program that imported a `tokenizer.json` ran only on the interpreter. Now `tok.encode(text)`, `tok.decode(ids)` and `tok.count(text)` run natively. [Proposal](../docs/proposals/native-local-models.md).

**Now:**
- **One opener.** `corvid_models::LoadedModel::open` opens a model file by its format on its default engine. The driver now uses it for every import without a backend choice, keeping its own code only for the two backend choices. The native runtime uses it to open whatever the program registered, so a file is opened one way at check time and at startup.
- **The registry holds any model kind.** The native registry is keyed as before and now holds a `LoadedModel`. A model call takes the tensor model from it and a tokenizer call takes the tokenizer, through one `opened` lookup. The embedded imports and the build's placement include tokenizers.
- **The calls.** `corvid_tokenizer_encode`, `_decode` and `_count` run `Runtime::call_tokenizer`, the interpreter's path, so the trace and replay are one implementation.
- **`native_ability`** accepts a tokenizer the program's own file imports.

**Proof:** `a_native_build_encodes_counts_and_decodes` (engines on): the tokenizer is placed beside the binary, and the binary answers `[1,3,2]|2|hello corvid world`, the interpreter's ids, count and text. The tokenizer tests (8), the model tests with engines, the backend-choice tests (5), the model export unit tests, the codegen library tests (63), the native-ability tests (44) and a clean workspace check also pass.
