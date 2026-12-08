# 2026-12-08: a failure inside a lambda inside a library no longer crashes its host

Inside a compiled library, a failure inside a lambda now returns `CORVID_CALL_RUNTIME_ERROR` to the host instead of ending it. This covers a lambda that `map`, `filter`, `any`, `all` or `fold` runs, and one an agent calls by name. With this, a failure a program can cause anywhere inside a library returns to its host. The exported ABI reference lists them under "When a call fails".
