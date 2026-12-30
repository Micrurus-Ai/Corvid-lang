# A refused amount comes back as it was sent

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A `Decimal` your program refuses with `Type.field.check(value)?` is given back as text in the refusal's `value`,** as a refused input's is: `"12.50"`. Before, `12.0` came back as a number and `12.50` had no `value` at all. `found` is unchanged.

This holds when the record the caller sent has a `Decimal` field of the name that was refused.
