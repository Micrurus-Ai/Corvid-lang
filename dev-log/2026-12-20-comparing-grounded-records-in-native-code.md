# Comparing grounded records and lists in native code

Backend roadmap: an operator whose result is a grounded boolean, on grounded records or lists (`row == other`), natively.

## What was wrong

`a == b` on two grounded lists, records or options ran on the interpreter, and `corvid build` refused it: "an operator whose result is a grounded number or boolean, on a grounded value other than a number, a boolean or a text". The comparison borrows its operands. But the ownership analysis decided borrowing on the type with only "untrusted" removed, so a grounded operand counted as consumed. Building it would have leaked both operands, so it was refused.

## What changed

- `lowering::compares_structurally(op, ty)` says whether a comparison is structural, judged on the plain type with untrusted, uncertain and grounded all removed. The ownership analysis (`dataflow/cfg.rs`) now asks it, so the analysis and the lowering read one rule for who releases a compared operand.
- The grounded operator's check (`grounded_number.rs`) admits a grounded operand that `==` or `!=` compares structurally. The lowering already gathers each operand's sources and compares the plain values.

## Tested

- `crates/corvid-codegen-cl/tests/parity/grounded_comparisons.rs`, on both engines with the leak count:
  - two grounded lists, equal and different;
  - a grounded `Option` read from a map by a grounded key;
  - two grounded records a prompt answered.
  Without the change, the build is refused.
- The whole parity suite (411), `corvid-codegen-cl` lib (72), `native_ability` (60), and the driver's grounded tests: `grounded_operands`, `tables_grounded` and `native_table_reads`.

## Not tested

- The sources on the boolean a comparison answers. Both engines carry them (the lowering gathers them before comparing), but the test reads only the boolean.

## Found

- The refusal this removes was reported at no place in the source (span 0..0). Other refusals in the same check may be too. Readiness item 12 already tracks giving every native refusal its line.
