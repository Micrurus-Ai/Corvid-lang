# 2026-12-03: Batch prompts can use tools

A `with batch` prompt can now take functions, so an overnight agent can use tools at the provider's batch price. Each model turn goes out as its own batch: the job waits for it, runs the functions the model asked for, then sends the next turn. A turn is never paid for twice.

This works with OpenAI models. An Anthropic model is refused with a clear message until Corvid supports Anthropic function calling.
