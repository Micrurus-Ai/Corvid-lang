# The refused item of a list is the one reported

This page is the record the next release's notes copy under "What changed meaning". It is not a release's notes by itself.

## Changed

A list sent as text repeats its name: `days=1&days=two`. When one item was refused, the refusal's `value` and `found` gave the first item sent, `1`, which was accepted. They give the refused one now, `two`, for a query and for an action's form, on `corvid serve` and on a built server.
