# 2026-12-08: Decimal and time errors inside a library no longer crash its host

Inside a compiled library called through `corvid_call_agent`, a `Decimal` division by zero or a duration or time past its range now returns `CORVID_CALL_RUNTIME_ERROR` with the runtime's message, instead of ending the host program.
