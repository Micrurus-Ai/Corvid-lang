# A run that caught a model's unusable reply replays

This page is the record the next release's notes copy under "what was fixed". It is not a release's notes by itself.

## What changed

A run that caught a model's unusable reply (a local model, an embedder or a reranker answering a number that is not finite) now replays. The trace's `model_result` for that call has a new optional field, `unusable`, with the model and Corvid's sentence for why the reply could not be used, and no outputs. Before, the call had no result in the trace, and `corvid replay` stopped with a divergence.

## What did not change

A usable reply's `model_result` is written exactly as before, and traces written by earlier releases replay as they did. The trace schema version is still 3.

## If you read traces yourself

A `model_result` may now carry `unusable` with empty `outputs`. A reader that reads `outputs` should check for it. An earlier release reading such a trace does not know the field, and does not replay that run correctly.
