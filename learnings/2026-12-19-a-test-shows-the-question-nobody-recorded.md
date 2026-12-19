# A test shows the question nobody recorded, and is quiet when it checks the answer

When a `try ... else` fallback answers in a test because a prompt has no recorded answer, `corvid test` now prints what `corvid run` prints: the question as it was asked and the line to paste into `answers/<prompt>.jsonl`. It used to print one line with neither, so how a `Decimal` or an `Int` is written into the question had to be guessed.

A test that checks the fallback's answer with `==`, and passes, prints nothing. That now covers what only computing makes of the answer:

```corvid-fragment
agent kind_of(name: String) -> Option<Kind>:
    return try Some(classify(name)) else None

calc kind_name(kind: Option<Kind>) -> String:
    return match kind:
        Some(_) -> "Sorted"
        None -> "Not sorted yet"

test an_unknown_item_is_left_unsorted:
    assert kind_name(kind_of("something nobody recorded")) == "Not sorted yet"
```

The answer is followed through a `calc` called with it, through `Some(...)`, `Ok(...)` and `Err(...)` around it, and through a `match` on it. An agent that is not a calc may do anything with the answer, so what it returns still prints the notice; so do a failing assertion, an answer nothing checks, and every `eval`.
