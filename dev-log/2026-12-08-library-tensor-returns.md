### A tensor that does not fit its shape inside a library returns to its host (LF-3c complete)

`Tensor.float32(values, shape)` and the other constructors stop in the runtime when the values do not fit the shape. Inside a library call that ended the host. It now returns `CORVID_CALL_RUNTIME_ERROR` with the interpreter's message, and the next call works. `shape()` past the Int range holds the same way, though no real tensor reaches it.

**How:** the plan counts the tensor constructors and `shape()` as able to fail, so the expansion hoists them. While held, the runtime returns an empty tensor or list in their place, which nobody reads. An empty tensor is used rather than a null pointer because the unwind releases the placeholder.

**Checked and left alone:**
- Model, tokenizer, embedding, speech and image calls are refused by name in a library build (`tools_via_registry`), so their runtime stops cannot run inside one. When native model calls reach libraries, their failures join this rule.
- The runtime's remaining `runtime_trap` and abort calls are internal compiler errors, which stay loud.

This completes LF-3c. Next are LF-2 (startup refusals and direct symbol calls) and LF-4 (lambdas, `match` arms, guards, parallel arms).

**Proof:** `a_tensor_that_does_not_fit_its_shape_inside_a_library_returns_a_runtime_error`: shapes `[3, 2]` and `[-2, 2]` for four values each return the error, then `[2, 2]` answers `2`.
