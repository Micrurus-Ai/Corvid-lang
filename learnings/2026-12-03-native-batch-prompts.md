# 2026-12-03: `with batch` prompts compile natively and to WebAssembly

A program with a `with batch` prompt now builds natively instead of falling back to the interpreter. If a native run reaches the batch prompt outside a durable job, it stops with the interpreter's message. Batch prompts wait for their answer only in the interpreter's durable jobs for now. In WebAssembly, a batch prompt comes from the host's `batchPrompts` object, not `prompts`. A host that runs batches provides it there; any other host gets a clear error that names the missing batch prompt.
