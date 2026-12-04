# 2026-12-03: native builds embed text

`model.embed(text)` now runs in a native build, for a hosted embedding model the program declares and for a local sentence-transformers folder it imports. `corvid build` places the local folder beside the binary, and `values()` and `==` on the result behave as on the interpreter. `rerank` and hosted speech and images still run on the interpreter.
