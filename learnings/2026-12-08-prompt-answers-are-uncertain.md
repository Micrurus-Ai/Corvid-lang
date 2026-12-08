# 2026-12-08: a prompt's answer has the type `Uncertain<T>`

```corvid
prompt classify(ticket: String) -> String:
    """Classify {ticket}"""

agent triage(ticket: String) -> String:
    label = classify(ticket)        # Uncertain<String>
    shout = label.to_upper()        # Uncertain<String>
    return shout                    # read as its String
```

The compiler now knows which values came from a model. You will see `Uncertain<T>` when you hover a variable and in error messages. Nothing else changes yet:

- An uncertain value goes wherever its plain value is wanted: a parameter, a return, a record field, `to_json()`.
- A variable holding one takes a plain value later (`label = "unknown"`).
- What you compute from one is uncertain too: an operator, a built-in method, a field, an index, a loop item, a name bound by a pattern.
- A grounded answer stays `Grounded<T>`, and a streaming prompt stays a `Stream<T>`.

You cannot write `Uncertain<T>` in source yet, and a program cannot read the confidence yet. Both come with the next slice (`value.confidence()`). Programs run exactly as before on both tiers.
