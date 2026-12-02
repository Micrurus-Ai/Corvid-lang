# 2026-12-02: typed streams arrive item by item from hosted models

`Stream<T>` prompts on OpenAI, Anthropic, Gemini and Ollama now yield each item as soon as the provider writes it, as local models do. Streamed Gemini and Ollama answers now respect `with max_tokens` and temperature, and every streamed answer records its token usage.
