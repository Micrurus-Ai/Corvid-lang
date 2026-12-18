### Forms in a built program

**Why.** `corvid build` refused every program that drew a form, so a built server could serve `std:ui` pages but not the forms that people use an application's actions through. Slice 2 of the [proposal](../docs/proposals/forms-in-native-code.md); slice 1 moved the drawing to `corvid_runtime::browser_forms`.

**What changed.**
- `crates/corvid-runtime/src/ffi_bridge/form_exports.rs` adds six runtime calls, one for each form builtin. Each takes a value's public JSON text and the decode plan of its type, and calls the drawing.
- `crates/corvid-codegen-cl/src/lowering/expr/form.rs` lowers each builtin. It encodes each value with the encoder `to_json` uses, and evaluates operands in the interpreter's order. Its declarations are in `lowering/runtime/form_funcs.rs`.
- `native_ability` accepts a form call whose every value native code can encode, through `corvid_codegen_cl::native_form_call`.
- `address_for`'s split into path parts and the query moved into the drawing, so both tiers use one copy.

**Decisions.**
- JSON text in place of a native slot: the runtime reads no native layout, and the encoder is already shared with `to_json`.
- The fields a page script reads come back as the native map itself. This build's JSON reader sorts an object's keys, so a map passed as JSON lost the interpreter's order, which is the record's declared order. `std:ui`'s `browser_record` and `browser_row` take that map. The runtime builds the map entry by entry, in order, with the native value builder (`typed_json::native_string_map_in_order`).
- `corvid-codegen-cl` now denies an unreachable match arm, so a merge that leaves an arm twice fails to build (Desktop's suggestion, after one such copy in `act_cmd.rs`).

**Tested.** `crates/corvid-driver/tests/native_forms.rs` runs three programs on the interpreter and as a built binary:
- every form builtin, including escaped text, a whole `Float`, a choice and an encoded address, compared byte for byte;
- the fields a page script reads, compared in order;
- an empty path part, refused on both with the same sentence.

Each successful run releases every allocation. Before this change `native_ability` refused all three programs. The driver's form tests pass, and `cargo check --workspace --all-targets` is clean.

**Not tested here.** A built server answering a page with a form, compared with `corvid serve`, and a refused form drawn again by a built server. That is slice 3.

**Found.** The starter board no longer stops at forms. Native code refuses a `match` arm in `move_card` that saves a table row with a record update. It is filed on the roadmap.
