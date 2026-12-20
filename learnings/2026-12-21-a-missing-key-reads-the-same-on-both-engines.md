# A missing map key reads the same on both engines

Growing a map's value in place under a key the map does not hold (`counts["cy"] += 1`) stops a built program, and a compiled library called from a host, with the interpreter's words:

```text
corvid: runtime error: the map has no key "cy" to change: set it first, with `map[key] = value`
```

Text keys are shown in double quotes, with a quote or backslash escaped, and `Int` and `Bool` keys bare, as the interpreter shows a value. A built program used to say `corvid: compound assignment requires an existing map key: missing key `cy``. The status a library call returns, `CORVID_CALL_RUNTIME_ERROR`, is unchanged.
