### A parameter outside its refinement inside a library returns to its host (LF-3c)

An agent's refined parameters are checked when the call starts, and a value outside its refinement called a handler that exited. Inside a library that ended the host, whether the host passed the value (`page(500)`) or Corvid code in the library did (`clamp(n)` from `doubled`). It now returns `CORVID_CALL_RUNTIME_ERROR` with the interpreter's message, `` `limit` is 500, outside `between(1, 50)`, in this call to `page` ``, and the next call works.

**How:**
- `OutagePlan::checks_parameters_on_entry` answers for the plan, the expansion and lowering.
- The plan counts such an agent as able to fail, so a caller in the library tests after calling it.
- The expansion makes a slot test the body's first statement. A held failure then unwinds by an ordinary return, and the ownership pass releases the owned parameters, as it does for any early return.
- Lowering passes `holds` to the entry check, which calls the holding handler with `corvid_runtime_may_hold` set only around the call.

**Design choice:** testing at the top of the body, rather than adding a special early return to the prologue, reuses the one unwind path every other LF failure takes. It needs no second copy of "which parameters to release".

**Not yet:** a tool or prompt argument outside its parameter's refinement, which is checked at the call site before the call. The tensor and model calls' `runtime_trap` stops are also still to do.

**Proof:** `a_parameter_outside_its_refinement_inside_a_library_returns_a_runtime_error` covers an Int parameter from the host, an Int parameter of an inner agent called from the library, and a String parameter. Each returns its error, then answers correctly.
