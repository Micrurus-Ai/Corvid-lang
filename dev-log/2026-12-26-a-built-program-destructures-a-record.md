# A built program destructures a record

Readiness 376. Proposal: [`docs/proposals/a-built-program-destructures-a-record.md`](../docs/proposals/a-built-program-destructures-a-record.md). The front-end part was agreed with the session that owns it before it was built.

## What changed

`corvid build` now builds a program that destructures a record:

```corvid
Decision { refund, cost, .. } = decision
Money { amount, .. } = cost
```

Before, the build refused it: "destructuring runs on the interpreter only".

- **The checker** records each field pattern's read type at the field pattern's span (`check_pattern_in`). It uses the `bound(...)` rule it already gives a name bound there, so a field of a grounded or uncertain record is typed as the name is.
- **The front end** fills `IrStmt::Destructure::bindings`. Each entry is a name, its local, its type, and its path of field reads from the value, each read with the checker's type (`IrDestructureBinding`, `IrFieldRead`). `pattern` stays, and the interpreter still binds it.
- **Native code** rewrites each destructure before any other pass (`corvid_codegen_cl::destructure_lets`). The value is bound once to a fresh local, then there is one `let` per name, reading its path from that local. The renaming of a name bound again with another type (`retyped_locals`), ownership and lowering then handle each name as they handle `refund = decision.refund`. The build check (`native_ability`) scans the same rewritten program, so the check and the lowering cannot disagree.
- The `Destructure` refusal is removed.

## Decisions

- **Types come from the checker, never re-derived.** Native code working out a field's type from the record layouts would be a second copy of the checker's rule, including the rule that grounds a field read from a grounded record.
- **A rewrite into `let`s, not native `match`'s binding.** `match` binds a name as a view into a subject it keeps alive. A destructured name outlives its statement, and the ownership pass already counts references for `let`.
- **The interpreter keeps its own reading for now.** Two readings of one statement can drift, so the test covers where they could differ. Moving the interpreter onto `bindings` is filed by its owner.

## Tested

- `parity::destructuring` (2 tests, each running on the interpreter and as a built binary and comparing the results; the built binary must release everything it made):
  - a flat record with `..`; a field that is itself a record, taken apart in turn; a field whose type is a choice, bound under a new name; a destructured name that shadows an outer one of another type; names that keep their values after the record is rebound; a destructure inside a loop;
  - a grounded record a prompt answered, whose destructured field is accepted where a `Grounded<String>` is required.
- Library tests of `corvid-types` (796), `corvid-ir` (55), `corvid-vm` (349), `corvid-codegen-cl` (78) and `corvid-driver` (340), the full parity suite, the checker's tests, and the corpus gate.

## Not tested

- A nested pattern (`cost: Money { amount }`), `_` or `name @ pattern` in a destructure. The checker allows them but the parser takes only bare names and `field: new_name`. The recorded path has no length limit, so they would need no change here.
- A destructure inside a lifted lambda or a `parallel:` arm.
- Windows and Linux.

## Found on the way

The checker's irrefutability rule for a destructure is wider than what the parser accepts. That's not a defect, since the parser is the narrower gate, and nothing is filed.
