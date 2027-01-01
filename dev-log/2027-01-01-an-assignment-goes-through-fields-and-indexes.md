# An assignment goes through fields and indexes in a built program

Readiness item 1213. `bill.rows[0] = 4` and `orders[i].paid = true` ran under `corvid run` and were refused by `corvid build`, as `+=` on a text in a list or a map was.

**Decision: rewrite, not lower.** Native code assigned to a field reached by fields and to an item reached by indexes, in two pieces of lowering that each know how a failed step is held in a library. A third for paths of both would repeat them. `mixed_place.rs` rewrites such an assignment before ownership analysis into what it means: each index, then the value, each in a local; then the container of the last step, read through the path; then one step assigned in it. Containers are shared and not copied, so this is the same assignment, and the order is the interpreter's.

**Text in an item** goes where a `Decimal` already went: the operator's call on the value the slot holds.

**A map in the middle of a path** does not arise: reading a map gives an `Option`, so the checker refuses `by_name["ana"].age = 4` before either engine sees it.

**Tested.** On Linux, each program on the interpreter and as a built program: fields and indexes in both orders, each kind of operator, another name for the same record seeing the change, a value that replaces the list the path goes through, text in lists and maps, a missing index or key, and a field's rule. In a built library, a failed step is the call's error. **Not tested:** Windows and macOS, which CI runs; memory under a leak checker.
