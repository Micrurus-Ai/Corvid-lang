# 2026-12-06: an ensemble can vote on any answer type with `corvid build`

An `ensemble` whose answer is a record, a list or another type now builds with `corvid build`:

```corvid
prompt review(change: String) -> Verdict:
    ensemble [a, b, c] vote majority
    """Review {change}"""
```

Members agree when they give the same value. Each answer is read into the declared type first, so the order a model wrote a record's keys in, or an extra key it sent, does not split the vote.

In the trace, an `ensemble_vote`'s `results` and `winner` for a non-text answer are its public JSON. This is the same with `corvid run`, whose form for these changed to match.
