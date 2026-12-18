# A built program asks a list whether it holds a value

The starter board's native server build stopped at `contains` on
`List<String>` in `board_page`. Native code ran `==` on every type the
checker lets it compare, through one runtime walk over a layout
(`corvid_structural_eq`), but `contains` had no lowering at all.

`contains` now lowers to `corvid_list_contains(layout, list, value)`,
which reads each slot and asks the same `corvid_structural_eq` that `==`
uses. There is no second comparison to drift from the first. The native
gate admits `contains` exactly where the lowering supports the element
type (`supports_list_contains`, which the lowering and the gate share),
and refuses by name anywhere else.

Considered: an inline loop in generated code per element type. Rejected
because it would be a second copy of equality for records, options and
results, which the runtime walk already handles.

Tested: `crates/corvid-codegen-cl/tests/parity/list_contains.rs` runs four
programs on the interpreter and as built binaries with allocations
counted. The programs cover text found and missing, an empty list,
numbers, truth values, decimals, records compared field by field, and
calls in a loop on freshly made lists. All four pass, and
`cargo check --workspace --all-targets` is clean. The failure before the
change is the board build's refusal quoted above. I did not rerun the
parity tests against the old code.

Not tested: lists of options, results or maps as elements, beyond what
the shared equality tests already cover for `==`. Not tested on Linux or
Windows here; CI runs those. The board now stops at `slice` on
`List<String>` in `board_page`, recorded on the backend roadmap.
