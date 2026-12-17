# Conflict values in native code

Issue #766, the third step of `docs/proposals/tables-in-native-code.md`. Native table writes wait on this.

## What was wrong

`Conflict<Row>` had no native form. The interpreter holds every table's conflict as a variant of one reserved type, `CONFLICT_TYPE_ID`. Native code refused the type in each place that asks about types, so a `match` on `Result<Book, Conflict<Book>>` was refused as "a value native code does not lay out yet".

## The decision

**A conflict is an ordinary sum type in native code, one per row type.** `conflict_record.rs` rewrites `Conflict<Row>` as `Type::Struct` with an id from a new reserved band, `CONFLICT_RECORD_IDS`, before ownership analysis, and declares it with the public JSON mapping's own declaration (`corvid_public_json::conflict_decl`). Building a case, `match`, reference counting and the decode plan are the ones every declared sum type uses. Nothing in them is new. This is how `FailureKind` and `Response<Body>` are already held.

Alternatives:

- *A layout of its own for conflicts* (a tag and one row slot). A second implementation of what a sum type is, and a second JSON reader. Refused under the single-source rule.
- *One sum type for every row type*, as the interpreter has. A native variant's field has one fixed type, so the row would have to be an untyped pointer with its own release path.

**Patterns and constructors keep the reserved id.** The IR writes `Changed(current)` and `Taken(row)` without the row type. Rewriting them would need a pass that walks every expression and pattern with its type, which the IR does not have in a mutable form. Lowering instead asks `conflict_record::sum_type_of(owner, type of the value)` in the two places a variant is looked up (the `match` pattern and the constructor), so there is one rule and no second walker.

**Which cases a conflict can be is not part of its layout.** `Conflict<Book>` from `save` (changed or deleted) and from `insert` (taken) share one sum type.

**The id band.** `CONFLICT_RECORD_IDS` sits below the `model.Outputs` band, and lowering's unresolved id moved to just below it, so it is still below every band. The existing test that no id or band overlaps covers the new band.

## Three tiers

Nothing new is written by a developer. The gain comes with writes: an action's conflict handling is the same `match` in a built server as under `corvid serve`, and the conflict an assistant's call gets back is the same JSON.

## What changed besides

- A program whose `main` returns a conflict, alone or in a `Result`, prints its public JSON from a built binary. It was refused and fell back to the interpreter.
- The sentence for a conflict as a command-line parameter no longer says tables are the reason: "native code does not read a conflict from the command line yet; build one inside the program with `Changed(row)`, `Deleted` or `Taken(row)`".

## Tested

- `cargo test -p corvid-codegen-cl --test parity -- conflicts`: four programs, each run on the interpreter and as a binary with allocations counted, on the default ownership pass and with `CORVID_DUP_DROP_PASS=0`. They cover each case built and matched, a conflict bound to a name and matched twice, two row types in one program, and a conflict written to JSON and read back by the runtime's builder.
- `conflict_record`'s unit tests, the reserved id test in `corvid-types`, and the driver's `a_conflict_built_and_matched_is_native`.
- By hand: a `main` that returns `Err(Taken(Book("Emma")))` prints the same line under `--target interp` and `--target native`.

## Not tested

- A conflict that comes from a table write. No table operation is native yet; the tests build the cases in the program, and the JSON test goes through the runtime's builder, which is the path a write will use. The writes' own tests hold the rest.
- A conflict as a command-line parameter: refused, as before.

## Found and left

`cl_type_for` still has an arm for `Conflict` whose sentence says tables run on the interpreter. The rewrite means lowering never reaches it, as with the arm for `Response` beside it. Both are removed when the last table operation is native.
