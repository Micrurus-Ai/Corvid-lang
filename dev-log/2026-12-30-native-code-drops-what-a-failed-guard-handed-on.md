# Native code drops what a failed guard handed on

Readiness 754, filed by Desktop with #1563. That change made a name a `match` pattern binds belong to its arm:
- a read in another arm or after the `match` is `E0346`;
- a pattern that binds a name already holding a value is `E0347`.

Native code still lowered the earlier rule, under which a later arm could read what an earlier arm's failed guard left.

## What changed

- **`crates/corvid-codegen-cl/src/lowering/expr/match_value.rs`:**
  - the variables that carried a failed guard's names to later arms (`handed_on`) are gone, with the two lists beside them (`let_go`, `held_before`);
  - a failed guard now only lets go of what its pattern made, then tries the next arm;
  - `refuse_a_read_native_code_does_not_hand_on` and its two refusals by name are removed. One refused a value taken out of a grounded `Option` (559), the other a value counted by reference bound before the `match` and again by a guarded pattern (561).
- **`crates/corvid-codegen-cl/src/dataflow/cfg.rs`:** an arm's reads leave out only its own pattern's names, no longer an earlier guarded arm's.

Nothing a program does changes. A program that would have reached the removed code is refused by the checker before native code sees it.

## Readiness

- 754 is done.
- 559 and 561 are closed: their programs can no longer be written.
- 557 is closed by #1563, as its own description says.

## Tested

- `corvid-codegen-cl`'s parity tests on `match`, guards, sum types and grounded values: 87 pass, the later-arms programs as they were.
- The crate's lib tests (88).
- `match_refusal_words`, `dup_drop_pipeline`, `edge_drop_placement`, `grounded_refusal_location` and `baseline_rc_counts` all pass.

No new test is added: this removes code no checked program reaches. #1563's tests of `E0346` and `E0347` hold that none can.
