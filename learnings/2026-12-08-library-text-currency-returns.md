# 2026-12-08: text and currency errors inside a library no longer crash its host

Inside a compiled library called through `corvid_call_agent`, a `split` by an empty separator, `chunks` smaller than one character and `format_currency` on an amount that would need rounding now return `CORVID_CALL_RUNTIME_ERROR` with the runtime's message, instead of ending the host program.

A compiled binary given `chunks(0)` now stops with `corvid: runtime error: ...` and exit code 1, like every other runtime error, instead of aborting.
