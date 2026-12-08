# 2026-12-08: an agent call outside a parameter's refinement inside a library no longer crashes its host

Inside a compiled library called through `corvid_call_agent`, calling an agent with an argument outside its parameter's `where` refinement now returns `CORVID_CALL_RUNTIME_ERROR` with the interpreter's message, such as `` `limit` is 500, outside `between(1, 50)`, in this call to `page` ``, instead of ending the host program. This holds whether the host made the call or Corvid code inside the library did.
