### A resumed job repeats nothing it already did (BR-1)

The first step of batch requests, and a fix on its own. A durable job resumes by running its agent again from the start, after a failure or an approval. Only function-calling prompts were journaled, so a plain prompt asked the provider again and a tool with a side effect ran again: a job resumed after an approval could charge a card twice.

Every model and tool call in a durable job is now journaled in the runtime, at the one place each passes beside the replay check, as a `call_result` checkpoint named `call/<kind>/<fingerprint>/<occurrence>`. Running the job again serves each recorded result. The occurrence counts identical calls in order, so the same tool called twice with the same arguments gets its own two results back.

Decisions:
- **One layer per call.** A function-calling prompt keeps its own journal for its turns and functions. Its requests carry a tool turn, and the calls inside its functions run inside `already_journaled`, a task-local marker, so the runtime journal skips both. Two layers would drift: the VM journal serves a function's result without running it, so the calls inside would not happen and every later identical call's occurrence would shift onto another call's answer.
- **Never journaled:** secret reads and random tokens, whose values are never recorded anywhere; replays, served from the trace; and streamed prompts, for now (filed).
- **Read once per attempt:** the job's checkpoints are loaded on the first journaled call and kept, not read per call.

**Proof:** `crates/corvid-driver/tests/job_journal.rs`: a job that fails after two visits and a greeting runs again and repeats none of them, the failed call runs again, the results come back in order; outside a job nothing is journaled. The runtime, VM, driver and CLI job suites pass.
