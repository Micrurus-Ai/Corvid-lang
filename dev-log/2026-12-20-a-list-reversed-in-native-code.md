# A list reversed in native code

`xs.reverse()` ran on the interpreter only, for every list, plain or not. `corvid build` refused it by name: "program calls `reverse` on `List<Int>`, which native code does not run yet". Found while widening what a list of grounded numbers may do natively: `reverse` was on that list's refusal list, but it was refused for every list before the grounded question came up.

**What.**

- `corvid_list_reverse` (new, `runtime/lists.c`) swaps the list's slots end for end, where the list is. An item only changes place, so nothing is counted again or let go.
- The code generator lowers `reverse` on any list whose items native code holds, the same rule `slice` and `append` keep (`native_list_slice`). It borrows the list as every method does and releases it when the list was made for the call.
- The build check (`native_ability`) takes the same rule, so the check and the lowering cannot disagree.
- A list of grounded numbers still refuses `reverse` by name. That refusal is in the grounded list's own rules, which an open pull request widens; it comes after.

**Decided.** In place, as on the interpreter: a second name bound to the same list sees it reversed on both engines, and the test holds that.

**Tested.**

- New `parity/list_reverse.rs` runs each program on both engines and counts allocations in the binary. It covers `Int`, `Float`, `Bool`, text, an empty list and a list of one; records reversed twice and summed; and a second name for the list. It failed before the change (the build refused `reverse`) and passes after.
- The driver's test that a refusal names a record as declared used `reverse` on `List<Note>` as its example. It now uses `is_some` on `Option<Note>`, which native code does not run yet (after `remove` on a map, built in the same pull request, stopped being one).
- Passed: `corvid-runtime` lib (868), `corvid-codegen-cl` lib (72), `corvid-driver` lib (293), `builtin_methods_e2e` (25), the parity suite, and `cargo check --workspace --all-targets`.

**Found.** Native code sorted no list and removed no map entry. Both are built in the same pull request ([sort](2026-12-20-a-list-sorted-in-native-code.md), [remove](2026-12-20-a-map-entry-removed-in-native-code.md)).
