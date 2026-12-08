### A compiled library runs the models it imports (NL-5)

A library build refused a model, tokenizer, `embed`, `speak` or `draw` call by name, so a host could not ship a Corvid library that runs a model. Now it can.

**How:**
- **The files:** `corvid_library_declare` also installs the model imports. The library's first call opens and hash-checks them beside the library file, which the runtime finds from its own image (`current_library_path`, the `dladdr` path the catalog resolves symbols through), never the host's working directory.
- **A file that can't be used:** a missing or changed file is a refused start (LF-2b). Each call returns `CORVID_CALL_RUNTIME_ERROR` naming the model and the path, and the next call after the host places the file runs.
- **Placement:** `corvid build` places the models beside every target it builds, not only a binary.
- **Lowering:** lowering no longer refuses these calls in a library. A hoisted call sets `corvid_runtime_may_hold` around its runtime call only, and the plan counts the calls as able to fail.
- **Failures:** the runtime exports hold a failure and return zero placeholders (a null tensor or record, empty text or bytes), which the unwind releases.

**Found while testing:** the first version crashed the host when the model refused its input. A crash report showed `corvid_tensor_to_list` called on a null tensor.
- **The missing entry:** the plan had no entry for model calls (an edit anchored on a comment from another branch had not applied), so the call was not hoisted.
- **The leak:** the hoisted tensor constructor before the call left its one-shot "checked" mark unconsumed, and the model call took it. The runtime held the failure with nothing testing after it.
- **Fixes:** the plan entry was added. LF-4b, in review as #347, clears that mark after each checked operation, so a missing plan entry stops loudly instead of crashing. This was the leak LF-4b fixed, seen happening.

**Proof:** `library_local_models.rs`:
- a library built with a model answers `[14.0, 26.0]` through `corvid_call_agent`;
- a call the model refuses returns its message as the call's status, then the next call answers;
- with the model removed, each call returns a refusal naming the model and the file, and once the host places it the call runs.
