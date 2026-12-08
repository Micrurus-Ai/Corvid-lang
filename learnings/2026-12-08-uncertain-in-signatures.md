# 2026-12-08: writing `Uncertain<T>`

```corvid
fn how_sure(label: Uncertain<String>) -> Float:
    return label.confidence()

agent pick(ticket: String) -> Uncertain<String>:
    return classify(ticket)

agent main(ticket: String) -> Float:
    kept: Uncertain<String> = pick(ticket)
    return how_sure(kept)
```

Write `Uncertain<T>` in the parameters or return type of a `fn` or an `agent`, or on a local, when the code needs the confidence. A parameter written `T` still takes a model's answer, as before; it just cannot ask for the confidence.

A plain value fits an `Uncertain<T>` parameter, at confidence 1.0, so `how_sure("certain")` works in a test.

Not yet (`E0263`): a record field, a tool's or a prompt's signature, a route, a table. These cross JSON, and `Uncertain<T>` does not have its JSON form yet. Write the plain type there.

Never: `Uncertain<Grounded<T>>`, `Grounded<Uncertain<T>>` or `Uncertain<Uncertain<T>>`. A grounded value already carries a confidence; ask it with `.confidence()`.
