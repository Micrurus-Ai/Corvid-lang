# A tool's or a model's answer with a calc rule builds for native code

A program whose tool or prompt answers with a type where a field is checked by a calc of your own (`title: String where short`) now builds with `corvid build` as well as running on the interpreter.

Neither engine runs the calc rule on such an answer yet. Both refuse it with the same words:

```
unusable reply: prompt `pick`: at `sku`: expected a value the calc `valid_sku` accepts, which decoding cannot check yet, found "SKU-123456"
```

Still refused for native code, naming the field and the rule: a job's argument holding such a field. It runs on the interpreter.
