# A built program slices a list

After `contains`, the starter board's native server build stopped at
`slice` on `List<String>` in `board_page`. Native code had no lowering
for `slice`.

`slice` now lowers to `corvid_list_slice(list, start, end, typeinfo)` in
the C list runtime, next to `concat` and `snapshot`. It clamps as the
interpreter's `ListCells::slice` does: `start` into 0..=length, then
`end` into start..=length. So a slice never fails on either tier, and
bounds that cross give an empty list. The new list retains each entry it
keeps. The native gate and the lowering share one predicate,
`native_list_slice`, which admits the element types `append` admits,
because the new list holds the same kind of slot.

Tested: `crates/corvid-codegen-cl/tests/parity/list_slice.rs` runs four
programs on the interpreter and as built binaries with allocations
counted. They cover text inside, past, before and across its bounds,
numbers where the slice is changed after it is taken (the source is
untouched), records sliced from a fresh list and from a name, and paging
through a list in a loop. All four pass. The failure before the change is
the board build's refusal.

Not tested: lists of options, results, maps or tensors as elements. The
gate admits them on the same slot rule, but no test slices them. Linux
and Windows are left to CI.
