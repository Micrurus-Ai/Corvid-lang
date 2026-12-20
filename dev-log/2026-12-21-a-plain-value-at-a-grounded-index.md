# A plain value stored at a grounded index

Found by the session that owns native code: `counts[at] = 9`, with `at: Grounded<Int>` and `counts: List<Int>`, was refused with "expected `Grounded<Int>`, got `Int`". The checker typed the slot by what reading it gives, and a read through a grounded index is grounded. Only the choice of slot came from a source; the slot of a `List<Int>` holds an `Int`.

**The checker.** A list's slot is typed by the list's element type, as a map's slot was already typed by the map's value type (a map's read is `Option<V>`, its slot `V`). One arm beside the map's, in `checker/stmt.rs`. What the list cannot hold is still refused, in the list's terms ("expected `Int`, got `String`"). Reading the slot back through the same index stays grounded.

**The interpreter.** With the checker passing the program, the interpreter stopped on it: its store path looked for an `Int` index and was handed the grounded value, "type mismatch: expected Int, got Grounded<Int>". So `counts[at] = at`, which the checker already accepted, could never have run either. The store path now finds the slot by the value inside a grounded index or key, as the read path (`IrExprKind::Index`) already did. For a map this matters more: a grounded key was used as the key itself. What is stored is what the program wrote; the index does not ground it.

**Native code.** No change: it already stored at a grounded index. One test runs a list and a map case on the interpreter and as a built binary and compares the result.

## Tested

- Seen failing first: `a_grounded_index_does_not_change_what_the_slot_takes` (the slot was typed `Grounded<Int>`), then, after the checker fix, `a_plain_value_is_stored_at_a_grounded_index_on_both_engines` on the interpreter (the store's type mismatch).
- After both fixes: `corvid-types` lib (625), `corvid-vm` lib, and in `corvid-driver`: `a_plain_value_at_a_grounded_index` (both engines), `place_assignment_e2e`, `grounded_local_constants`, `a_missing_key_in_a_map_compound`.

## Not tested

The full suite; CI runs it.
