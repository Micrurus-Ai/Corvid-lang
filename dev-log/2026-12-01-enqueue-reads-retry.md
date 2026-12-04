# 2026-12-01: `corvid jobs enqueue` reads the agent's `@retry`, and never retries by default

**What shipped.** A job's retries come from:
1. `--max-retries`, when given;
2. else the agent's `@retry(max_attempts: N)` as N - 1, read from the program `--source` names, with an action's `@retry` being its agent's;
3. else none.

**Why.** `--max-retries` defaulted to 3. So a job enqueued without the flag was retried three times whatever its agent declared, and nothing read `@retry` at enqueue (the book called it a follow-up). Retrying repeats paid model calls, so how often is the author's choice, never a silent default. No retries is the one default that repeats nothing. Refusing a job enqueued without the flag would have broken the documented commands and other sessions' scripts, for no gain in safety.

**Tests.** `crates/corvid-cli/tests/jobs.rs` `a_jobs_retries_come_from_the_flag_else_the_agents_retry_else_none`: `@retry(max_attempts: 4)` gives 3, no `@retry` gives 0, the flag wins, and without the program 0.
