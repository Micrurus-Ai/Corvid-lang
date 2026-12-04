# 2026-12-04: a Float too large for an Int no longer crashes a library's host

Inside a compiled library called through `corvid_call_agent`, turning a Float that is too large, infinite or NaN into an Int (`to_int`, `floor`, `ceil`, `round`) now returns `CORVID_CALL_RUNTIME_ERROR` with `expected a finite Float within Int range` instead of ending the host program.
