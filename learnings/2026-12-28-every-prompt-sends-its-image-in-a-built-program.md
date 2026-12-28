# A built program sends an image from every prompt but a streamed one

A prompt that takes an image (`PromptImage`) now builds with `corvid build` when it asks several models (`ensemble`), works in stages (`progressive`), checks itself (`adversarial`) or calls functions. The picture goes to every model the ensemble asks, to every stage, with every function call's request, and to the adversarial check's first stage, exactly as `corvid run` sends it.

An ensemble chooses its models counting the picture, on both engines, so a model whose context cannot hold it is not chosen.

A prompt that streams its answer and takes an image still runs only on the interpreter; `corvid build` refuses it by name.
