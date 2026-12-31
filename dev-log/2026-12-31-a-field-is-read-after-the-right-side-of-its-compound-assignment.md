# A field is read after the right side of its compound assignment

Found by the automated review on #1067, never answered until now. Native code rewrites `bill.amount += price` on a text-held scalar field as `bill.amount = bill.amount + price`, which reads the field before it runs the right side. The interpreter runs the right side first. A record passed to an agent is the caller's record, so `bill.amount += bump(bill)`, where `bump` sets the amount to 20 and answers 1, gave 21 on the interpreter and 11 in a built program.

## Confirmed

`corvid run --target interp` printed `21.00` and `--target native` printed `11.00`. A parity test with that program, and a second compound assignment after it, failed before the change (`11.50 n!` against `21.50 n!`).

## What changed

The rewrite now gives the right side a local of its own first, then assigns `bill.amount = bill.amount + value`. The local's number comes from the one scan of an agent's locals the ownership pass already uses, made visible to the crate rather than written again.

## Tested

On macOS:
- The new parity test fails before the change and passes after, with nothing left unreleased.
- The whole native code generation suite passes.

## Not tested

Windows and Linux, which CI runs.
