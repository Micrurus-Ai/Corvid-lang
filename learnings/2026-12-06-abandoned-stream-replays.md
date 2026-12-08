# 2026-12-06: a run that stops reading a stream early can be replayed

```corvid
for piece in explain(topic):
    answer = answer + piece
    if answer.length() >= 200:
        break
```

A run that left a streamed answer early, by `break`, `return` or a client disconnecting, used to record a model call with no result. Replaying that run failed with "the trace holds no result for the streamed prompt".

Now the pieces received before the loop left are recorded as the call's result, and the replay reads the same pieces and leaves at the same place. This holds with `corvid run` and `corvid build`.

The usage ledger gets an entry for such a call too. Its tokens are not known, because a provider reports them on a stream's last chunk, so a billed provider's entry has an unknown cost. It does not count toward a `@budget` yet.
