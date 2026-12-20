# A list sorted in native code

`xs.sort()` ran on the interpreter only. `corvid build` refused it by name: "program calls `sort` on `List<Int>`, which native code does not run yet". Found while building native `reverse`, in the same pull request.

**What.**

- `corvid_runtime::list_order` (new) is the order `sort` puts items in: `ints` by value, `floats` by their total order (`-0.0` before `0.0`, a NaN after every number), `texts` by their bytes. It is what the interpreter's `ListSort` arm does.
- `corvid_list_sort` (new, `ffi_bridge/list_sort.rs`) sorts a native list's slots in place with those functions and a stable sort, as the interpreter does, so equal items keep their order on both. An item only changes place, so nothing is counted again or let go.
- `corvid_codegen_cl::native_list_sort` says how a list is sorted: by the item's equality layout, for `Int`, `Float` and `String`, the item types the checker lets a list sort. The lowering and the build check both ask it.

**Single source.** The order is in one place. The interpreter's `ListSort` arm held the same three comparisons inline; it now calls `list_order` too, a change in the other session's area made with its agreement. Both engines use a stable sort (`slice::sort_by`).

**Tested.**

- New `parity/list_sort.rs` runs each program on both engines and counts allocations in the binary. It covers whole numbers with negatives and repeats, empty and one-item lists, decimals with `-0.0` and `0.0` written out, text in byte order (capitals, an accented letter, a prefix), and a second name for the list seeing it sorted. It failed before the change (the build refused `sort`) and passes after.
- Two driver tests used `sort` as their example of a refused method; they now use `is_none` on an `Option`, which native code does not run yet.
- Passed: the crates' tests and the parity suite, listed in the pull request.

**Not tested.** A NaN in a list: native code and the interpreter both stop on `0.0 / 0.0`, so no program makes one to sort.
