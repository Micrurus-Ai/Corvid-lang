# A model is told a broken rule in the same words

When a model's reply, a tool's answer or text read with `T.from_json` breaks a field's built-in rule, the refusal now says the sentence a run stops with: where the value is, what to write, the value, and the rule as you wrote it.

```
`age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)
```

This is the text `with repair N` sends back to the model on its retry, on the interpreter and in a built program, and the message of the `JsonError` a refused `from_json` gives. The place is the value's path in the JSON (`lines[1].quantity` for a value inside a list). A rule with `else "..."` is told in your words, in the same shape:

```
`quantity`: Order between 1 and 99 (this value is 100, which `between(1, 99)` refuses)
```

Other refusals, such as a value of the wrong kind or a missing field, keep their words ("at `age`: expected Int, found a string").
