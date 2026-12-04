# 2026-12-04: overflow inside a Corvid library no longer crashes its host

When a program calls a compiled Corvid library through `corvid_call_agent`, an integer overflow or a division by zero inside the agent now comes back as `CORVID_CALL_RUNTIME_ERROR`, with a message such as `runtime error: integer overflow`. The host keeps running, and the check costs nothing measurable. A list index out of bounds, a failed `where` check and Decimal errors still end the host; they are next.
