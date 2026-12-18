# A misspelt field gets a "did you mean"

2026-12-17. Market readiness item 175, its first point.

## What was done

`b.autor` on a `Book` with an `author` field said "no field named `autor` on type `Book`", with the help "check the declaration of `Book` for the correct field name". The help now names the field: "did you mean `author`?", when a declared field is within two edits. A name close to no field keeps the old help.

- The rule is `corvid_ast::spelling::nearest_name`, written once beside `edit_distance`, the measure every "did you mean" in Corvid uses.
- `TypeErrorKind::UnknownField` gains `nearest`. A declared record's field access fills it; the other nine places that raise the error pass `None` for now.

## Found and fixed

The resolver carried a second copy of the edit distance, which counted a swap of two letters as two edits. `Urgnet` was not matched to `Urgent` there, though the rest of Corvid would match it. It now calls the shared rule, and the copy is removed, in a commit of its own.

## Tested

- `corvid-types` `tests::misspelt_fields` (new): `autor` names `author`, a swap (`ttile`) names `title`, and `publisher` names nothing and keeps the old help.
- `corvid-ast` `spelling` test (new) for `nearest_name`. 622 checker and AST tests and 42 resolver tests passed. `cargo check --workspace --tests` is clean.
- By hand: `corvid check` prints "Help: did you mean `author`?".
- Not tested: the nine other places that raise the error, such as an imported record or a stream's fields. They still give the old help; filling them in is the same one line each.
