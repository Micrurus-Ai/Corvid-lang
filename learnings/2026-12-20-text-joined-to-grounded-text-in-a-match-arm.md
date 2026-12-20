# Text joined to grounded text in a match arm builds natively

A `match` arm that joins text to a grounded value now builds with `corvid build`, as it already ran under `corvid run`:

```corvid
return match asked(notes):
    Ok(reply) -> "answer: " + reply
    Err(why) -> why
```

Before, the built program was refused as "this match requires the interpreter".
