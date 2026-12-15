# 2026-12-15: a model that reasons first can answer a prompt

Some models, Mistral's large ones among them, write their reasoning and then their answer as separate parts. Corvid now reads the answer from such a reply; before, the call failed with "response missing `choices[0].message.content`".

A prompt's result is the answer only. The model's reasoning is not part of it.

Mistral is reached as a server that speaks OpenAI's API:

```text
CORVID_MODEL=openai-compat:https://api.mistral.ai/v1:mistral-large-latest
OPENAI_COMPAT_API_KEY=...
```
