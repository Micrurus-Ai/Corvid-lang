# `from_json` and table reads of a calc-checked record build for native code

A program that calls `Order.from_json(text)`, or reads a table, where a field is checked by a calc of your own (`sku: String where valid_sku`), now builds with `corvid build` as well as running on the interpreter.

Neither engine runs the calc rule there yet. Both refuse every value of the field with the same words:

```
at `sku`: expected a value the calc `valid_sku` accepts, which decoding cannot check yet, found "SKU-123456"
```

and a stored row read back stops the run with

```
a stored `Item` row breaks `Item.sku` must be valid_sku: it holds "SKU-1", which the calc `valid_sku` has not checked here
```

Still refused for native code, naming the field and the rule: a tool's or a model's answer, and a job's argument, holding such a field. They run on the interpreter.
