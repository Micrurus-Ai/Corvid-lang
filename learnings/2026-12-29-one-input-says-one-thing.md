# One input says one thing, however it is sent

A posted form with a field the program does not declare is refused by the field's name, as a JSON body with an undeclared key already was: `extra=1` answers "`extra`: This is not a field of what is expected here." The fields Corvid's own forms add still go through, and so do a link's extra parameters (`utm_source`) and a verified provider's. In a form written by hand, a button with a `name` is a field: leave the name out, or declare it.

A JSON body that gives a key two values is refused by the key, at any depth, as a form with a field given twice already was: "`title`: Give one value here." It holds for a route, an action, an assistant's call, a grant, `corvid act --json` and a job's payload.

What was typed is not repeated in either answer, in a log or in a trace. Both hold on `corvid serve` and on a built server. See [the backend guide](../docs/guides/backend.md).
