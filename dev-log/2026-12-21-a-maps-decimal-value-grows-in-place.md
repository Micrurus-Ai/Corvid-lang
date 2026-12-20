# A map's Decimal value grows in place

From the backend list: `totals["ana"] += 2.20` on a `Map<String, Decimal>` was refused by the checker, where the same operator on a `Decimal` local, field or list item is accepted. Found by the session that owns native code while building `+=` on a list's `Decimal` item.

## What was wrong

A compound assignment on a map's slot cannot reuse the ordinary operator check, because reading `m[k]` gives an `Option`. So the checker had its own small table for it: every operator for an `Int` or a `Float`, `+` for text and a list, and nothing else. `Decimal` was never added. The refusal also named the operator as the compiler holds it: "expected `a compound operator valid for `Decimal``, got ``Add=``".

## What changed

- `+=`, `-=` and `*=` are accepted on a map's `Decimal` value. The interpreter already ran them through the one checked operator function, so the arithmetic is exact and a missing key stops the program as it does for an `Int`.
- `/=` on a map's `Decimal` value gets the error every other division of a `Decimal` gets (E0507, "dividing `Decimal` values must say how to round the result"), not a generic mismatch.
- An operator a value's type does not have is written as the source writes it: "got `-=`".

## Runs where

The interpreter. **A built program refuses a compound assignment on a map's `Decimal` value by name** (it accepts one only for an `Int` or `Float` value), so nothing is compiled wrongly; the native half is added by the session that owns native code in the same pull request, with one test that runs both engines, before the item is ticked.

## Tested

- `place_assignment_e2e::a_maps_decimal_value_grows_with_the_operators_a_decimal_has`: `+=`, `-=`, `*=` and the exact result. It failed before the change (three "got ``Add=``" style errors) and passes after.
- `an_operator_a_maps_value_does_not_have_is_refused_in_the_sources_words`: `/=` on a `Decimal` gets E0507, and `-=` on text says "got `-=`". Its first form failed before the change.
- `place_assignment_e2e` and `builtin_methods_e2e`: 29 passed. The checker crate's unit tests: 625 passed.

## Not tested

- A built program: the native half is not built yet.
- A missing key with a `Decimal` value has no new test; it takes the path the `Int` case takes.
- Other value types in a map (`Duration`, a time) keep being refused; they are not in this change.
