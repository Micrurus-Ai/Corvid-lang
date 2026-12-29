# A refused form says what was expected and what was found

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Added

**A value refused in a form or a query has `expected` and `found` beside the `refused` list,** as the same value refused in a JSON body has. They are written whenever the first refused value was refused by its type or by a built-in rule, on `corvid serve` and on a built server.

The same value, `seats` sent as `0` to a field declared `seats: Int where between(1, 6)`:

| Sent as | Before | Now |
| --- | --- | --- |
| JSON, `{"seats": 0}` | `"expected": "a number between 1 and 6", "found": "0"` | the same |
| a form or a query, `seats=0` | neither key | `"expected": "a number between 1 and 6", "found": "0"` |

- **`expected`** says the same words however the value arrived: what a built-in rule allows (`a number between 1 and 6`), the type for text that is not a value of it (`Int`, `Decimal`), and a choice's options for an option it does not have (`one of Small, Large`).
- **`found`** is the text as it was sent (`0`, `two`), or what a rule measured for a list (`a list of 3 items`). A required field left out is `no value (the field is missing)`, as it is in a JSON body.
- A value refused by a `calc` rule of your own has `field` beside the list and no `expected` or `found`, in a form as in JSON.

No key was removed or renamed, no `error` code or status changed, and no entry of `refused` has a new key. [What may change](../stability.md) says output meant for programs keeps its field names and that fields may be added; this adds two.

**What to do:** nothing. A caller that read `expected` and `found` for a JSON body can now read them for a form and a query too.

## Fixed

**A form's or a query's refused text says the same `rule` a JSON body's refused value does,** in its entry of `refused` and beside the list. `rule` is the key a program branches on, and for three kinds of text it named the type another way than JSON did. The guide says `rule` is the rule as the source writes it, or the expected type; `struct` was neither.

| Refused in a form or a query | `rule` before | `rule` now, as in JSON |
| --- | --- | --- |
| an option a choice does not have, `size=Huge` | `struct` | `one of Small, Large` |
| a required choice left out | `struct` | the choice's name, `Size` |
| text for an optional field that is not a value of its type, `floor=two` for an `Option<Int>` | `Option<Int>` | `Int` |
| an optional field's name given twice | `Option<String>` | `String` |

Every other `rule` is what it was. **What to do:** if a program compared `rule` to `struct` or to an `Option<...>` name for a refused form, compare it to the value on the right.

## What did not change

A form is `application/x-www-form-urlencoded`. The words of `message` and `detail` are the same.
