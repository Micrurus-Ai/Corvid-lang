# 2026-12-08: `value.confidence()`

```corvid
agent triage(ticket: String) -> String:
    priority = classify(ticket)
    if priority.confidence() < 0.5:
        return "needs a person"
    return page_on_call(priority.to_upper())
```

`confidence()` gives a `Float` from 0 to 1: how sure the model was of the value. It works on a prompt's answer and on anything computed from it (an operator, a built-in method, a field, an index, a loop item, a pattern binding), at the least confidence of what went in. A grounded value answers too. A plain value has no confidence, and asking is a compile error.

A confidence gate (`trust: autonomous_if_confident(0.8)`) now also reads the confidence of a value a built-in method produced. Before, `page_on_call(priority.to_upper())` skipped the gate.

Limits today:

- A program that calls `confidence()` runs on the interpreter. `corvid run` picks it for you; `corvid build` refuses the program and names the call.
- You cannot write `Uncertain<T>` in a signature yet.
