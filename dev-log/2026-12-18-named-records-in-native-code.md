### A record written with named fields runs in native code, in a `match` arm too

**The finding.** `corvid build --target=server` on `corvid new board` refused `move_card` (#894). Its `Some(card)` arm is `Card.save(Card { column: move.to, ..card })`. Native code refused three things in it:
- a record written with named fields, anywhere in a program;
- a table call inside a `match` arm;
- `Err(Deleted)` inside a `match` arm.

**Built.**
- `lower_struct_literal` (`crates/corvid-codegen-cl/src/lowering/expr/constructors.rs`) builds the record in the interpreter's order:
  - the spread first, read without being consumed;
  - then each named field, in the order written;
  - then each field's refinement, in the order the interpreter holds them. That is declaration order when there is a spread, and the written order without one, so the same field is reported when two are out of range.

  It shares the allocate-and-store step with the positional constructor (`store_record`), so the two cannot drift.
- A `match` arm may now hold `Ok`, `Err` and `Some` around a value, a record with named fields, and a table call (`result_match::operand_supported`). Each of these consumes or only reads its parts the way a constructor or a tool call already does in an arm.
- `NotNativeReason::NamedStructLiteral` is gone. The checker gives every named record the plain record type, so nothing is left for it to refuse.

**Found on the way, fixed.** The ownership dataflow (`dataflow/cfg.rs`) counted a named field's value as only borrowed. A stored field is consumed, the same as a constructor's argument. That was never exercised while native code refused these records. Now the field is consumed and the spread is borrowed.

**Proof.**
- `crates/corvid-codegen-cl/tests/parity/named_records.rs` runs each program on the interpreter and as a built binary and counts the binary's allocations. The cases are:
  - a spread and named fields;
  - a spread kept and reused;
  - the refinement order with a spread and without one;
  - an arm that builds and wraps a record.
- `crates/corvid-driver/tests/native_table_writes.rs::a_match_arm_saves_a_record_built_from_the_row_it_found_on_both` covers `move_card`'s shape, with the same answers and every allocation released.

**Tested.**
- `cargo test -p corvid-codegen-cl` and `cargo test -p corvid-driver`: all passed.
- `corvid verify --corpus tests/corpus`: fails only on the deliberate fixture.
- `cargo check --workspace --all-targets`: no warnings.

**Not tested:** Linux and Windows builds, which CI runs.

**Still open on #894.** The starter board now stops at its `atomic:` block, which is built in #895. Building and serving the whole board from both servers is the last step of #894, after #895.

**Interpreter and native.** The same programs give the same answers, refusals and allocation counts on both.
