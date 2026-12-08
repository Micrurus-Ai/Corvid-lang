### An assignment that fails inside a library returns to its host (LF-3c)

Inside a library call, an assignment that failed ended the host. That covered integer overflow in `total += n` (on a local, a field, a list item or a map entry), `xs[i] = v` out of bounds, `counts[k] += 1` for a key the map lacks, and `page.limit = 500` against `where between(1, 50)`. Each now returns `CORVID_CALL_RUNTIME_ERROR` with the message a binary prints, and the next call works.

**How:**
- One question, `OutagePlan::assignment_can_fail`, answers for both passes. The expansion puts the slot test after such a statement, as it already did after an `approve`, and lowering holds that statement's failures. The two passes cannot disagree about which assignments are tested.
- An agent containing such an assignment counts as able to fail, so its callers test after calling it. The approval walk became `any_stmt`, which takes the statement test.
- Lowering sets the "hold the next check" mark before each check the statement makes (each index, then the arithmetic) and clears it after. A Float compound on a list item consumes no mark, so without the clear the mark would have leaked into the next unhoisted operation.
- A held list write goes to the zeroed stand-in slot the held list read already uses. A heap item stored there is released, since no list owns it.
- A held map write leaves the map as it was, since a map's aliases see each update, and releases the key it would have taken. The C handler asks the runtime through `corvid_library_hold_missing_key` before it stops.
- The `corvid_runtime_may_hold` store is now one helper, `set_runtime_may_hold`, shared by the hoisted-operation, refinement and map paths.

**Proof:** `an_assignment_that_fails_inside_a_library_returns_a_runtime_error` exercises an overflow, list writes at 7 and -1, a String list write out of bounds, a missing map key and a refined field. Each returns its error, and the next call to the same agent answers correctly.
