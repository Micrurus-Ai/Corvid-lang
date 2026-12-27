# A built program destructures a record

Destructuring runs on the interpreter only. `corvid build` refuses a program that writes it:

```text
program destructures a value (`Decision { refund, amount } = d`) - destructuring runs on the interpreter only
```

This proposal makes a built program run it, with the same result.

## The design in a program

```corvid
type Money:
    amount: Int
    currency: String

type Decision:
    refund: Bool
    cost: Money
    note: String

agent main() -> String:
    decision = Decision(true, Money(1200, "USD"), "late delivery")
    Decision { refund, cost, .. } = decision
    Money { amount, .. } = cost
    return refund.to_string() + " " + amount.to_string()
```

`corvid run` prints `true 1200`. After this change the built binary prints the same.

## How

A destructure is written with bare names and `field: new_name`, and `..` for the fields left out. The parser takes nothing else here. The checker holds the pattern to irrefutable shapes (names, `_`, `name @ pattern` and record patterns of those), which is wider than the parser lets anyone write. Each name the pattern binds is therefore a path of field reads from the value: `decision` gives `refund` as `.refund`. The front end records a path of any length, so a nested pattern, should the grammar take one, needs no change here.

1. **The front end records each binding with its path and type.** `IrStmt::Destructure` gains `bindings: Vec<IrDestructureBinding>`. Each entry holds the local, its name, its type, and the field path from the value. The checker records each field pattern's read type at its span, by the rule it already uses for a name bound inside a grounded or uncertain record. The path's intermediate types are recorded too, so no later stage re-derives a field's type. A grounded record's field is grounded by the checker's rule, and the path carries that type as the checker gave it.
2. **Native code lowers it as plain bindings.** It evaluates the value once into a local it owns. Each binding is then a chain of field reads with the recorded types, bound as a `let` binds, so the existing ownership pass retains and releases them as it does for `x = d.refund`. The temporary is released when it falls out of use.
3. **The interpreter keeps its own path.** It binds through the pattern machinery `match` uses. A test runs the same programs on both engines and compares their output, so the two cannot drift silently. Moving the interpreter onto the recorded bindings too would leave one implementation. That is left to its owner and is not needed for this slice.
   *Done after this slice (2026-12-26):* the interpreter now binds each name from `bindings` too, reading each step of the path as `value.field` reads it, and `IrStmt::Destructure` no longer carries the untyped pattern. Both engines read one typed path. See `dev-log/2026-12-26-both-engines-destructure-through-one-typed-path.md`.

## Alternatives considered

- **Native code re-derives each field's type from the record layouts.** That is a second copy of the checker's field-typing rule, including the rule that a field read from a grounded record is grounded. Rejected under the single-source rule.
- **Reuse native `match`'s pattern binding.** It binds each name as a view into the subject, which is safe because the `match` keeps the subject alive for the arm. A destructured name outlives its statement, so every binding would need hand-written retains. The ownership pass already does this for `let`. Rejected.
- **The front end replaces `Destructure` with `let` statements.** This gives both engines one path, but `Destructure` is read in about thirty places across both areas, and the interpreter's error for a mismatch would change. It is too wide for this slice, though it is the end state named in step 3.

## Three tiers

- **Backend:** a built program and a built server run destructuring as `corvid run` and `corvid serve` do.
- **Interface:** nothing changes.
- **AI:** nothing changes. A program an assistant writes with destructuring now builds.

## Stability

No program's answer changes on the interpreter. A program `corvid build` refused now builds. The IR gains a field and loses nothing.

## Slices

1. One slice, on both engines: the recorded bindings (front end), native lowering, and removal of the refusal. One test runs programs with a flat record, a field that is itself a record taken apart in turn, a field whose type is a choice under a new name, `..`, a name that shadows an outer one of another type, names used after the value is rebound, a loop, and a grounded record. Each runs on both engines, the outputs are compared, and the built binary must release everything it made.

The front end's part (`corvid-ir/src/lower.rs` and the IR type) is in the other session's area. That session is asked before it is built.
