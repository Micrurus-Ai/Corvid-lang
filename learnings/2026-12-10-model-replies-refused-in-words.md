# 2026-12-10: a model's reply that breaks a range is told so in words

When a prompt's typed output, or a tool's result, breaks a `between` or `len_between` refinement, the message is now:

```text
field `age` on `Person` must be a number between 0 and 150, and 969 is not
```

Before, it quoted the source: "violates the declared refinement `between(0, 150)`". This sentence is what `with repair N` sends back to the model, so the model is now told the rule in words it can act on. A refused request already used the same words.
