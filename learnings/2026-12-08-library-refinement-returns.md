# 2026-12-08: a record outside its refinement inside a library no longer crashes its host

Inside a compiled library called through `corvid_call_agent`, building a record or variant with a value outside its field's `where` refinement now returns `CORVID_CALL_RUNTIME_ERROR` with the same message the interpreter gives, such as `` `Search.limit` must be between(1, 50), but this value is 500 ``, instead of ending the host program.

Assigning such a value to a field of an existing record, and calling an agent with a parameter outside its refinement, still end the host for now.
