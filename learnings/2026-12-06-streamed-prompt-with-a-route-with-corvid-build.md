# 2026-12-06: a streamed prompt with a `route` with `corvid build`

A streamed prompt that names its model now builds with `corvid build`:

```corvid
prompt explain(topic: String) -> Stream<String>:
    route:
        _ -> fast
    """Explain {topic}"""
```

The same holds for a `rollout` and for `progressive` stages. As with `corvid run`, such a prompt is answered whole and its loop reads one item: choosing a model needs the whole call. A streamed prompt with none of these clauses is read piece by piece as the model writes it.

`with max_tokens` and `with min_confidence` are checked on the whole answer before the loop reads it.

Not yet with `corvid build`, each refused by name: `escalate_to`, an `ensemble` or `adversarial` streamed prompt, and a stream of typed items with a `route`.
