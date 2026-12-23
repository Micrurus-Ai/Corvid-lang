# A broken rule is told in plain words

A value that breaks a built-in rule is now told what to write, in the same sentence a server gives a person at a form, followed by the value and the rule as you wrote it:

```
`Order.name`: Write text of 1 to 10 characters that is not blank (this value is "   ", which `len_between(1, 10) and not_blank` refuses)
```

This is what a run stops with (`corvid run`, `corvid test`, `corvid serve`), what a built program stops with, and what the compiler says when a constant breaks the rule (E0402 for a field, E0406 for an argument, E0269 for a constant call). An argument says which call it was in:

```
`limit`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses, in this call to `page`)
```

A list is asked to be sent ("Send a list of 1 to 3 items"). A rule with `else "..."` is told in your words instead, as before.
