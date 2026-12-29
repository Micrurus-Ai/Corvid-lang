# A refused form says what was expected and what was found

A value refused in a form or a query now has `expected` and `found` beside the `refused` list, as the same value refused in a JSON body has: `seats=0` for `seats: Int where between(1, 6)` answers `"expected": "a number between 1 and 6", "found": "0"`. `expected` says the same words however the value was sent. `found` is the text as it was sent, or `no value (the field is missing)` for a required field left out. A value a `calc` rule of your own refuses has `field` and neither of the two, as in JSON.

A refused form's `rule` now names a type the way a JSON body's refusal does. An option a choice does not have is `one of Small, Large` and a choice left out is the choice's name, where both said `struct`; text for an `Option<Int>` that is not a number is `Int`, where it said `Option<Int>`.

Both hold on `corvid serve` and on a built server. See [the backend guide](../docs/guides/backend.md).
