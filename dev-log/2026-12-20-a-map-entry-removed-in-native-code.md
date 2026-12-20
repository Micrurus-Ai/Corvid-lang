# A map entry removed in native code

`m.remove(key)` ran on the interpreter only. `corvid build` refused it by name: "program calls `remove` on `Map<String, Note>`, which native code does not run yet". Found while building native `sort`, in the same pull request.

**What.**

- `corvid_ordered_map_remove_at` (new, `runtime/ordered_map.c`) takes out the entry that `corvid_ordered_map_find` found. It lets the key go, moves the entries after it up one place so the rest keep their order, and leaves the value's reference to the caller. The interpreter's map does the same with `shift_remove`.
- `corvid_codegen_cl::native_map_remove` says which `remove` calls native code runs: one on a map native code holds. The lowering and the build check both ask it.
- The lowering finds the entry as a read does, and on a hit reads the value, removes the entry and makes the `Option` from the value. A read retains the value; a removal takes over the reference the map held.

**Tested.**

- New `parity/map_remove.rs` runs each program on both engines and counts allocations in the binary. It covers a present key, a missing key and the last key; the order of what is left; text keys and values, including a key set again after it was removed; whole-number keys; and a second name for the map seeing the entry gone. It failed before the change (the build refused `remove`) and passes after.
- Three driver tests used a refused method as their example; they now use `is_some` and `is_none` on an `Option`, which native code does not run yet.
- Passed: the crates' tests and the parity suite, listed in the pull request.

**Found.** Native code runs no number method (`abs`, `min`, `max`, `pow`, `sqrt`), no `Option` question (`is_some`, `is_none`, `ok_or`), no `map_err` and no `range`. Filed on the backend roadmap; these are among the first methods a program reaches for.
