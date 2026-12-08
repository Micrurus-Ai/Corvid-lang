# 2026-12-08: a compiled library runs the models it imports

A library built with `corvid build --target=cdylib` or `--target=staticlib` can now call the models it imports: ONNX models, tokenizers, local embedding models, and hosted `embed`, `speak` and `draw`. The build places each model beside the library, and the library opens and checks it at its first call.

A missing or changed model, or a call the model refuses, comes back to the host as `CORVID_CALL_RUNTIME_ERROR` with the reason, and the host keeps running.
