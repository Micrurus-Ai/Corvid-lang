# 2026-12-08: a value with no JSON form inside a library no longer crashes its host

Inside a compiled library called through `corvid_call_agent`, writing a NaN or infinite `Float` with `to_json`, or passing one to a tool or prompt, now returns `CORVID_CALL_RUNTIME_ERROR` with the message `to_json: the Float inf has no JSON form`, instead of ending the host program. The tool is never called.
