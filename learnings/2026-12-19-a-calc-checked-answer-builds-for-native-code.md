# A record with a calc rule builds for native code wherever it is decoded

A program whose tool or prompt answers with a type where a field is checked by a calc of your own (`title: String where short`), or whose agent takes such a record (`agent issue(new: NewPermit)`, called from a route or run as a job), now builds with `corvid build` for every target, as well as running on the interpreter.

Neither engine runs the calc rule on such an answer, or on a job's argument, yet. Both refuse it with the same words:

```
unusable reply: prompt `pick`: at `sku`: expected a value the calc `valid_sku` accepts, which decoding cannot check yet, found "SKU-123456"
```

A record your own code builds, or a route's or an action's input, is checked by the rule on both engines.
