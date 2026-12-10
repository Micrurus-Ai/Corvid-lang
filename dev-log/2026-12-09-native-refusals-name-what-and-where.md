### A native refusal says which method, which agent and which line (market readiness, item 12)

**The gap.** A real app was refused with "program calls a builtin method on Int, which native code does not run yet": no method, no line. In a program of any size the author had to search for it.

**Fix**, in `crates/corvid-driver/src/native_ability.rs`:

- **Where.** The scan remembers the innermost expression it refused and the agent whose body holds it (`NativeRefusal`, from `native_refusal`). `corvid run --target native`, the automatic fallback line and `corvid build` print the reason followed by the place: "program calls `sort` on `List<String>`, which native code does not run yet (in `main`, line 3)". It applies to every reason found in a body, not only methods.
- **Which method.** A builtin method is named from the method table by its receiver's type. When the receiver does not find it (a method reached through a wrapper), the refusal printed "a builtin method"; it now names the method from its kind (`json_decode_strict`).

`native_ability` and `NotNativeReason` are unchanged for callers that match on the reason.

**Narrowed, and why.** The line is given for a program of one file. A compiled program does not record which file an imported agent came from, so a span could be read against the wrong source; with imports only the agent is named. A reason raised for a whole statement (a destructuring, an `atomic:` block) names the agent and no line, because the scan records expressions.

**Proof.** In the file's tests: `a_refusal_names_the_method_the_agent_and_the_line`, `a_method_is_named_from_its_kind_when_its_receiver_does_not_find_it`, `a_refusal_outside_a_body_names_no_place`. Driver unit tests (269). The printed text was checked from the command line for `corvid run --target native` and `corvid build`.

**Not checked.** The review's own program was not available, so which method printed as "a builtin method on Int" is not known; the fallback now names any such method by its kind.

**Filed.** The second half of item 12 stays open on the list: track native parity for common builtins and the `Caller` parameter. And: record the source file on each compiled agent, so the line is given for programs of several files and for statements.
