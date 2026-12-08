### A tool or prompt argument outside its refinement inside a library returns to its host (LF-3c)

A tool's or prompt's refined parameters are checked at the call site, before the call. A value outside its refinement called a handler that exited, which inside a library ended the host. It now returns `CORVID_CALL_RUNTIME_ERROR` with the interpreter's message (`` `text` is "everyone", outside `len_between(1, 5)`, in this call to `shorten` ``), and the next call works.

**How:**
- When the call is hoisted in a library, lowering holds the argument check, which is its own `outage_checked` mark. An unhoisted call, such as one in a lambda, still stops.
- The arguments after the failing one are still encoded, since encoding has no effect.
- The tool and prompt entry points then return at once while a library stop is held (`outage::library_stop_held`). A tool's effect cannot be taken back, and a model call costs money, so neither may run with an argument its declaration refuses.
- The entry points return the zero result a held outage already returns, and the test after the call unwinds.

**Design choice:** the runtime entry points refuse, rather than compiled code branching around each call. That keeps one place that guarantees nothing runs after a held failure, and it covers every argument check, not only refinements.

**Proof:** `a_tool_or_prompt_argument_outside_its_refinement_inside_a_library_returns_a_runtime_error` counts the host tool's calls. The tool is called 0 times on the refused argument and once on the accepted one. The prompt answers from the test's mock model on the next call.
