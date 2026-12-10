# 2026-12-10: a calc can be a field's rule

A field can be refined by a calc that takes the value and returns `Bool`, with a message for people:

```corvid
calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
```

Every `Order` built in code now has a valid `sku`. A refused value stops the run with the field, your message and the value. With constants, it is a compile error.

The rule is an ordinary calc: test it with `test`, call it from code.

This is the first slice, and it is on the interpreter. Until the next slices land:

- `corvid build` and `corvid run` on native code refuse a program with a calc rule and say to use `corvid run --target interp`.
- A value of a calc-refined type cannot be read from JSON yet (a request body, a form, a tool call, a model's reply); it is refused, naming the field and the rule, never accepted unchecked.
- A parameter cannot be refined by a calc yet; a range still works there.
- The rule must be declared in the same module as the type.
