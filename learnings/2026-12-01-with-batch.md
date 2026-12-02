# 2026-12-01: `with batch` sends a prompt to the provider's batch API from a durable job

`with batch` on a prompt sends it to the provider's batch API, which answers within hours at about half the price. The prompt runs in a durable job. The job records what it is about to submit, submits, and waits without holding a worker. It checks the batch, and carries on when the answer arrives, with every call it already made served from its journal. A batch is never submitted twice.

- Outside a durable job, or to a provider with no batch API, the call is refused by name and never sent ordinarily.
- Declare `batch_input_cost_per_million` and `batch_output_cost_per_million` on the model to be charged the batch price.
- For now the interpreter runs batch prompts, and the OpenAI and Anthropic batch APIs come next.
