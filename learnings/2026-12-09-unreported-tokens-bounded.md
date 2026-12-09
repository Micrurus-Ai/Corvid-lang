# 2026-12-09: a compiled program charges a model call it was not told the size of

Some providers and local servers answer without saying how many tokens they used. A compiled program used to charge such a call $0 against its `@budget`, while `corvid run` charged it the bytes sent and received. Now both charge the byte bound. A tokenizer makes at most one token per byte, so the charge is never less than the call cost:

```corvid
@budget($0.50)
agent brief(notes: String) -> String:
    return summarize(notes)
```

The usage record marks such a figure `cost_bounded`, an upper bound rather than the provider's count, as it marks a stream left early.
