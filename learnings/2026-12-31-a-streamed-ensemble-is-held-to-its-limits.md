# A streamed ensemble is held to its limits

A streamed prompt with an `ensemble` is held to its `min_confidence` and `max_tokens` in a built program as on the interpreter. Its confidence is the lowest member's times the share that agreed, so two of three agreeing is at most two thirds; its tokens are every member's answer together. Before, a built program let such a stream through.
