# 2026-12-04: a list index out of bounds inside a library no longer crashes its host

Reading `xs[i]` past the end of a list inside a compiled library, called through `corvid_call_agent`, now returns `CORVID_CALL_RUNTIME_ERROR` with `list index 5 out of bounds for length 3`, and the host keeps running. Assigning past the end, a failed `where` check and Decimal errors still end the host; they are next.
