### A list read out of bounds inside a library returns to its host (LF-3b)

After LF-3a, integer arithmetic failing inside a library returned to the host, but `xs[i]` with a bad `i` still trapped. It now returns `CORVID_CALL_RUNTIME_ERROR` with the message a program stops with, `list index 5 out of bounds for length 3`, and the next call works.

**Now:** `OutagePlan::traps` counts a `List` index as something that can fail in a library build; a map's lookup is an `Option` and never fails. The expansion hoists the read into its own `let` with the slot test after it. In the read's failure block, `checked_list_slot` calls `corvid_library_index_failed(index, length)` and returns the address of a zeroed stand-in slot instead of one inside the list. The element read is 0 (a NULL reference, which retain and release accept), and the test after the statement unwinds before it is used.

**Kept trapping:** an index assignment, since storing a value into the stand-in would leak it. The unmatched-`match` trap is unreachable, since exhaustiveness is checked before lowering. Refinements, the runtime's own stops (Decimal, time, text) and Float out of Int range are LF-3c.

**Proof:** `a_list_index_out_of_bounds_inside_a_library_returns_a_runtime_error` reads past a list of `Int` and a list of `String` (counted references), each followed by a successful call. `cdylib_catalog` (16), native parity (306) and `cdylib_emission` (13) pass.
