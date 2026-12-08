# 2026-12-08: a mis-shaped tensor inside a library no longer crashes its host

Inside a compiled library called through `corvid_call_agent`, building a tensor whose values do not fit its shape now returns `CORVID_CALL_RUNTIME_ERROR` with the interpreter's message, instead of ending the host program.
