### A record outside its refinement inside a library returns to its host (LF-3c)

A record or variant built with a value outside its field's `where` refinement (`Search(query, 500)` where `limit: Int where between(1, 50)`) called a runtime handler that printed the message and exited, which inside a library call ended the host. It now returns `CORVID_CALL_RUNTIME_ERROR` with the interpreter's message, and the next call works.

**How:**
- The outage plan counts the construction of a type with a refined field as able to fail in a library build, and the expansion hoists it with the slot test after it. A refinement on a type it does not constrain is counted too, which costs only a test, so the plan does not need a second copy of which types a refinement checks.
- The construction takes the codegen's one-shot "this is checked" mark before lowering its arguments, so only the hoisted construction's own checks may hold. A construction inside a lambda or an argument is not hoisted and keeps stopping.
- The `corvid_runtime_may_hold` byte is set only around the handler call, not the whole construction. Setting it for the whole region would have let a lambda run by an argument (`Search(xs.map(...), 5)`) hold a failure with nothing testing after it.
- In a library the checks call the new `corvid_refinement_hold_int` and `corvid_refinement_hold_text`. These hold the message and return, or else call the existing stopping handlers, so a binary prints exactly as before.

**Design choices:** Holding at the construction rather than at the check alone keeps one rule for every LF-3 failure: the runtime holds only where compiled code tests the slot next. The text form of a held String uses `serde_json`, the form the interpreter prints, which the C handler copies by hand for the binary.

**Not yet:** a refined field assignment (a statement the expansion does not hoist), and a refined parameter at agent entry, which needs an early return that releases the parameters.

**Proof:** `a_record_outside_its_refinement_inside_a_library_returns_a_runtime_error`: a `limit` of 500 and an empty `query` each return the error naming the field, then `books:5` comes back.
