# A form requires a field its own rule refuses when empty

2026-12-18

A text field checked by a calc of your own is now `required` in a form when that calc refuses empty text. The person is told before the form is sent, not after.

```corvid-fragment
calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

calc short(s: String) -> Bool:
    return s.length() <= 40

type Label:
    sku: String where valid_sku
    note: String where short
```

`form_for` draws `sku` as `required`, because `valid_sku("")` is `false`. It draws `note` without it, because `short("")` is `true`, and the server accepts an empty note.

The compiler finds this by running the calc once on `""` while it compiles the program. A calc only computes, so its answer is the one the server gives. If the calc does not finish within the compiler's step budget, the field is not marked, and the server still checks the value.

A built program refuses a calc rule by name today, so this applies to `corvid run`, `corvid serve` and `corvid test`.
