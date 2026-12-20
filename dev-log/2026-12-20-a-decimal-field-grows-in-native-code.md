# A `Decimal` or time field grows with `+=` in native code

`bill.amount += price`, on a record's field that holds a `Decimal`, an `Instant` or a `Duration`, now builds and runs in native code with the interpreter's answer. Before, native code took a compound operator on a field only for `Int` and `Float`, and refused a program with any other by name, so a built program could not keep a running total in a record.

**How.** The rewrite that already turned `total += price` on such a local into `total = total + price` now turns `bill.amount += price` into `bill.amount = bill.amount + price`, through a field of a field too. That is a plain field assignment, which native code runs: it releases the field's old text and holds the field's rule on the new value, so a ruled field (`amount: Decimal where between(0.01, 100000)`) is checked once on what the sum made, as the interpreter checks it. One rewrite, before ownership analysis, so lowering gains no second path for the same statement.

The alternative was a branch in the field-assignment lowering that called the `Decimal` operator on the loaded field. That would have been a second place where compound assignment on a text-held value is lowered, beside the local rewrite, with its own ownership of the old value to get right.

**Checked on the way.** Native code's field path takes a compound operator when the right side is an `Int` or a `Float`, whatever the field's type. A `Decimal` field multiplied by an `Int` (`bill.amount *= 2`) could have run integer arithmetic on the field's text. It does not: the checker converts the `Int` to a `Decimal` first, so the program was refused by name before this change and is rewritten now. The parity test holds that case.

**Tested.**

- `crates/corvid-codegen-cl/tests/parity/decimal.rs`: `+=`, `*=` with an `Int`, and `-=` on a `Decimal` field, and on a field of a field, same digits as the interpreter, no leak. Seen refused by name before the change.
- `crates/corvid-codegen-cl/tests/parity/time.rs`: `+=` and `-=` on `Instant` and `Duration` fields.
- `crates/corvid-driver/tests/a_range_on_a_decimal.rs`: the `+=` that carries a ruled field past its range now runs on both engines and stops both with the same sentence; 7 of 7 passed.
- The whole parity suite, `native_ability`'s tests, `place_assignment_e2e` and `builtin_methods_e2e`.

**Not tested.** A compound assignment into a list's item that holds a `Decimal` (`prices[0] += 1`) is not part of this change and was not tried. Postgres was not run; nothing here touches a table.
