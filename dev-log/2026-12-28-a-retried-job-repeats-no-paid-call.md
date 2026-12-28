# A retried job repeats no paid call

2026-12-28. Readiness 631. Both engines call the runtime methods changed here. Each kind of call is tested on the interpreter; one test runs the interpreter and a built program on one job, for an embedding (see "Not tested" for the kinds a built program was not run with).

## What was wrong

A durable job keeps a journal of the calls it finished, so a job that runs again is served their answers. Only a prompt and a tool call read it (`llm_dispatch.rs`). `embed`, `speak`, `draw`, `transcribe`, `rerank`, a call to an imported model file and a streamed connector call never looked: each was made again on every retry, and a hosted one was paid for again.

Reproduced before the fix, on the interpreter, with a job that makes the call, fails at a later tool call and is run again, against a local HTTP stub that counts requests: 2 requests for one embedding, one `speak`, one `draw`, one hosted `transcribe` and one streamed connector call each. The item's text says table writes read the journal; they do not in a durable job (see "Found").

## What changed

- **One place, `runtime/paid_calls.rs`.** `Runtime::paid_once` looks the call up in the job's journal, serves what an earlier attempt recorded, or makes the call and records its answer. `embedding_calls`, `media_generation` (speech and images), `transcription_calls`, `rerank_calls` and `model_calls` make their call through it, at the point where each already chose between a live call and a replay. A local transcript is a stream, so `speech_calls` uses the two halves, `paid_lookup` and `paid_record`, and records when the stream ends complete.
- **A streamed connector call** is a tool call, so `connector_stream` looks it up under the name a tool call with those arguments has, and records it when the stream ends complete.
- **What is recorded is what the trace records**: the outputs of the call's `model_result`, read back by the reader a replay uses (`TensorValue::from_json`, `MediaCall::recorded_media`, `recorded_transcript`). So there is one writer and one reader of each answer's form, and a vector comes back to the bit: the workspace builds `serde_json` with `float_roundtrip`.
- **A call is named** `call/<kind>/<fingerprint>/<occurrence>` as every journaled call is, with the kinds `embedding`, `speech`, `image`, `transcription`, `rerank` and `local-model`, and a fingerprint of what a replay matches the call by: its name, the model's identity and its recorded inputs. A recording is named by its SHA-256 and length, as in a trace; no input is stored.
- `DurableJobContext::lookup` is the job's half of `journal_lookup`, moved out so both callers use it. No behavior of a prompt or a tool call changed, and their labels are as before.

## Decisions

- **Tools, connectors, MCP, Python and `std:http` were already journaled.** Each is a tool call through `dispatch_tool`, which looks up and records every tool but a secret read and a random token. The book says so: "no paid model call and no tool with a side effect is repeated". Nothing to change there; the streamed connector call was the one tool call that went round it.
- **A tokenizer is not journaled.** It runs in-process in microseconds, reaches no provider and gives the same answer each time. A test names it as the one exception, so a new file that records a model call and does not go through `paid_calls` fails that test.
- **A local model's run, a reranking and a local embedding are journaled** though no provider is paid: they cost seconds of CPU, and the item names them.
- **Only an answer is recorded.** A failed call, a hosted transcript's failure, and a stream that failed or that the program stopped reading are made again, as a failed prompt is.
- **No size limit.** The journal has none for a tool's result, an HTTP body included, so a picture or a recording is stored whole (base64 in the queue's database). The book says so. A limit would be a policy choice of its own.
- **A request held for approval is left as it was** (833 under "Found"). Its record refuses a call it does not hold before the approved step, so a request recorded by this release and approved by the next would be refused for an embedding its record never held. That needs the record to say what it covers, which is a design of its own.
- **Stability** ("data and traces written by an earlier release are read by every later one"): a journal with none of the new entries resumes. What it holds is served under the unchanged names, and a call it lacks is made once and recorded. A test builds such a journal by hand.

## Tested

In WSL on the Windows host, one run each:

- **Before the fix**, `cargo test -p corvid-driver --test a_retried_job_repeats_no_paid_call`: 2 passed, 7 failed. Each failure is a count of the stub's requests: 2 where 1 is right for speech, an image, a hosted transcript and a streamed connector call; 3 where 2 is right for an embedding (one run outside a job, then the job's two attempts); 4 where 2 is right for the same embedding made twice; 2 where 1 is right for the job resumed on an earlier release's journal. The two that passed hold what was already true: a failed call is made again, and nothing is recorded outside a job.
- **After**, the same command: 9 passed. With `--features local-models`: 14 passed. The five more rewrite the journal between the two attempts, so the second attempt's answer shows it came from the journal: a reranking, a model file's run, a local embedding, a local transcript, and `a_built_program_and_the_interpreter_share_the_record_of_an_embedding`, which runs the interpreter then a built program on one job, and a built program then the interpreter on another, each served what the other recorded.
- `cargo test -p corvid-runtime --lib`: 1220 passed, 2 ignored. It includes `paid_calls`' two tests: the kinds keep their names, and every file of the runtime that records a `model_call` makes it through `paid_calls` (the tokenizer named as the one exception).
- `cargo test -p corvid-driver` for `job_journal` 3, `embedding_calls` 5, `speech_synthesis` 5, `image_generation` 4, `hosted_transcription` 5, `connector_streams` 7, `connector_stream_failures` 7, `batch_prompts` 8, `a_function_calling_prompts_retry_resumes_from_the_job_journal` 2, `protocol_lifecycle` 15: all passed.
- `cargo check --workspace --tests`: finished with no error.

## Not tested

- The five tests that need local models were written with the fix and were not seen failing before it. Before the fix nothing recorded these calls, so each would stop at "the journal holds no ... call".
- A built program with `speak`, `draw` or a model file's run in a job. They reach the same `Runtime` methods (`ffi_bridge/media_exports.rs`, `model_exports.rs`), as `embed` does, which the both-engines test holds; no test runs them built. A built program has no `rerank`, `transcribe` or streamed connector call to test.
- A job run by `corvid jobs run` or `corvid serve`'s durable runs end to end. The tests bind a runtime to a job, as the worker does.
- A queue on anything but SQLite, a picture of real size in the journal, Windows and macOS.
- The full workspace test suite and `scripts/both_engines.py`. CI runs them on the pull request.

## Found

Not filed; reported to the owner's session to number and file.

- **831. A table write in a durable job is made again when the job runs again.** `recorded_table_op` (`runtime/table_replay.rs`) reads a held request's record only when the run is not a durable job; in a job every table operation runs live. The readiness item 631 says table writes read the journal; they do not. A job that inserts a row, fails later and is retried inserts it twice. Read from the code, not reproduced. Stronger needs a decision about reads (fresh, as a held request's check is, or served).
- **833. A request held for approval makes these calls again on each approval.** Its record holds prompts, tools and table operations. An embedding, speech, an image, a transcript, a reranking, a model file's run and a streamed connector call before an `approve` are made, and paid for, on each approval, though the release record for held requests says every model call is recorded. Left out here because the record refuses a call it does not hold before the approved step, so recording them needs the record to say what it covers, or a request held across an upgrade is refused.
- **835. The journal has no size limit and nothing removes a finished job's answers.** A picture or a recording is now stored whole in the queue's database, as a tool's result and an HTTP body already were.
- **837. An Ollama embedding model ignores `OLLAMA_BASE_URL`.** `embedder_for` (`runtime/embedding_calls.rs`) builds `OllamaEmbedder::new`, fixed at `http://localhost:11434`, while prompts on Ollama read the variable (`llm/ollama.rs`). A program whose Ollama is elsewhere reaches it for prompts and not for `embed`. Read from the code.
- **839. A hosted transcript's recorded failure replays as a local model's.** `replayed` (`runtime/speech_calls.rs`) gives `LocalModelFailed` for both; a hosted model's live failure is `AdapterFailed`. The words a person reads differ between a run and its replay.
