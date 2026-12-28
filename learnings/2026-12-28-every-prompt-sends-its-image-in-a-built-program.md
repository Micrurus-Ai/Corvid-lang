# A built program sends an image from every kind of prompt

A prompt that takes an image (`PromptImage`) now builds with `corvid build` when it asks several models (`ensemble`), works in stages (`progressive`), checks itself (`adversarial`), calls functions or streams its answer (`Stream<...>`). The picture goes to every model the ensemble asks, to every stage, with every function call's request, and to the adversarial check's first stage, exactly as `corvid run` sends it.

An ensemble chooses its models counting the picture, on both engines, so a model whose context cannot hold it is not chosen.

A streamed answer that is not sure enough and is handed to a stronger model (`with escalate_to`) sends that model the picture too, with the answer so far.
