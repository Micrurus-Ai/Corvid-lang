# 2026-12-01: a streamed prompt in a durable job is not paid for twice

A prompt that streams its answer (`-> Stream<String>`) inside a durable job is now journaled like any other model call. When the job runs again after a failure or an approval, it receives the same chunks it received the first time, without asking the provider again. A stream that broke part-way is not recorded, so the next run asks again.
