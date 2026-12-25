# A local reranker's or embedding model's bad answer can be caught

A local reranker that gives a score that is not a finite number (NaN or an infinity), or a local embedding model that gives such a vector, now gives an unusable reply, as a local ONNX model does. `try ... else` runs the fallback, and `on error retry` asks again:

```corvid
found = try ranker.rerank(question, passages, fn (p) -> p.text) else []
```

Before this, the run stopped and the fallback never ran. Without `try`, the run still stops, with a sentence naming the model and the score or vector that was not finite. A model that cannot run at all, such as a missing file, still stops the run, because asking again would not help.
