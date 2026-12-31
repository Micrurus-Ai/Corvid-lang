# A run that caught a model's unusable reply replays

A local model, an embedder or a reranker that answers a number that is not finite gives an unusable reply, which `try ... else` catches and `on error retry` asks again. The trace now records that reply as the call's result: `model_result` carries `unusable` with the model and Corvid's sentence, and no outputs. `corvid replay` gives the call the same failure, so a run that caught it replays and takes the same path. Before, the trace had the call and no result, and replay stopped at the next step.

Traces written before this replay as they did. A usable reply is written exactly as before.
