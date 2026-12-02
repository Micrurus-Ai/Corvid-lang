# 2026-12-01: `with batch` works with OpenAI models

A `with batch` prompt routed to an OpenAI model now goes through the OpenAI Batch API from a durable job, at the batch price. The job submits once, waits while the batch runs, and reads the answer exactly as an ordinary call's, structured types included. Anthropic models come next.
