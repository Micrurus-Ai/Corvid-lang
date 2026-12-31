# An amount in a map is updated as one in a name

## What it is

`total *= boxes` multiplies a `Decimal` by a whole number a name holds. `totals["ana"] *= boxes` was refused: "expected `Decimal`, got `Int`". The automated review of #1071 found it. `%=` was refused in a map as well, for every value.

Reading a map's item gives an `Option`, so the checker cannot use the operators' own rule for `m[k] op= value` and has a short list of its own. That list had fallen behind.

## Decision

The list takes what the operators' rule takes for a `Decimal`: another `Decimal` or an `Int`, with `+=`, `-=`, `*=` and `%=`. A `Float` is still refused, and so is `/=`, which is written with its rounding. Both engines ran the update already.

## Tested

- `an_amount_in_a_map_is_updated_as_one_in_a_name`: the four updates, each by a named whole number, a named amount and two literals, on an amount in a map, in a list and in a name. The three give one answer, by the interpreter and as a built program. On the code before, the program is refused.
- A `Float` and a division with no rounding are still refused.
- The library tests of `corvid-types` (825).

## Not tested

A `Duration` in a map, which `+=` still refuses and a name allows. It is on the readiness list.
