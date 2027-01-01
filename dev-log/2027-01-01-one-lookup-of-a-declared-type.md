# One lookup of a declared type

Readiness item 717, after 715 and 1215 to 1221 showed what its copies cost. "Which declaration does this type name, in this file or another" was written out in nine files that read the lowered program, and twice in the checker. They ask `corvid_ir::declared_type_id` or `declared_type` now, and the checker has one lookup, in a file of its own. No change in behaviour.

**Left as they are:** three places that do something else with each spelling (`lowering/expr/mod.rs` looks through the wrappers first, `shown_rows.rs` in native code says what cannot happen, and lowering makes the one spelling).

**Tested.** On Linux: the checker, lowering, the contract's and the interpreter's library tests, the runtime's forms, generated forms in native code, imported choices, and the two tests of types from another file on both engines and both servers. **Not tested here:** the full suite, which CI runs.
