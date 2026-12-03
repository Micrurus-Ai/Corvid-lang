# 2026-12-03: Prompts that call functions work with Anthropic models

A prompt that takes functions, such as `lookup: (String) -> String`, now runs on Anthropic models as it does on OpenAI ones. The model can ask for a function call, Corvid runs the function and sends back its result, and the prompt returns the model's final answer.

This also works with `with batch`, at Anthropic's Message Batches price.
