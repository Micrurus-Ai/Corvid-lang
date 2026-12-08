# 2026-12-08: a tool or prompt argument outside its refinement inside a library no longer crashes its host

Inside a compiled library called through `corvid_call_agent`, calling a tool or prompt with an argument outside its parameter's `where` refinement now returns `CORVID_CALL_RUNTIME_ERROR` with the interpreter's message, instead of ending the host program. The tool is never called and the model is never asked.
