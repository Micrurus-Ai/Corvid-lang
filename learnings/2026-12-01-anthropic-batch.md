# 2026-12-01: `with batch` works with Anthropic models

A `with batch` prompt routed to an Anthropic model now goes through Message Batches from a durable job. If the provider turns a submission down (a rate limit, a bad request), the next run tries again. If a submission ends without a clear answer, the job stops and names the request to look for in the Anthropic console, because Anthropic's batches cannot be looked up by it and Corvid never risks paying for a batch twice.
