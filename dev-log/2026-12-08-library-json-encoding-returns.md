### A value with no JSON form inside a library returns to its host (LF-2a)

A NaN or infinite `Float` has no JSON form. Writing one with `to_json`, or passing one to a tool or prompt (whose arguments are encoded as JSON), exited the program. Inside a library call that ended the host. It now returns `CORVID_CALL_RUNTIME_ERROR` with the binary's message (`to_json: the Float inf has no JSON form`). The tool is never called and the model never asked.

**How:**
- The plan counts `to_json` as able to fail, so the expansion hoists it like a Decimal method.
- A hoisted tool or prompt call in a library sets `corvid_runtime_may_hold` around each argument's encoding call only, after the argument is lowered. Nothing else in the argument runs with the byte set.
- Both runtime encoders hold and return an empty String nobody reads.
- The tool and prompt entry points then return at once, through the `library_stop_held` check added for refined arguments.

**Design:** this splits the proposal's LF-2 into three slices, now that LF-3c handled most of the kinds it listed:
- LF-2a: values with no JSON form (this slice);
- LF-2b: startup refusals, kept and returned by every call rather than exiting at the first;
- LF-2c: a `corvid_last_failure` for hosts that call an exported symbol directly.

The proposal records each.

**Proof:** `a_value_with_no_json_form_inside_a_library_returns_a_runtime_error`: `(1e200 * 1e200).to_json()` and `echo_number(1e200 * 1e200)` each return the error, the host tool is called 0 times, and the next calls answer `"9.0"` and `9.0`.
