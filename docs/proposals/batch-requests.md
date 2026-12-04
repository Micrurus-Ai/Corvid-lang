# Batch requests: `with batch`

**Status:** built 2026-12-01 (BR-1 to BR-4). Proposed the same day; the syntax, `with batch` on a prompt, was agreed in review item 14, and frontend's answer set the receipt, built as [durable action runs](durable-action-runs.md).
**Owner:** backend and AI (Mac session).
**Roadmap:** B7 in [AI breadth](ai-breadth.md) and the [backend-ai-roadmap](../backend-ai-roadmap.md).

## The problem

A provider's batch API (OpenAI Batch, Anthropic Message Batches) answers within hours at about half the price. A program that classifies ten thousand tickets overnight should be able to say so in one word, and get the price, without the program waiting in memory for hours or paying twice.

Today a durable job cannot wait for hours. Three facts from the current runtime decide the design:

- **A resumed job re-runs its agent from the start.** That is how jobs resume after an approval, and how provider protocols resume (`runtime/protocol_dispatch.rs`).
- **Re-running repeats work.** Only prompts that call functions are journaled (`interp/prompt/journal.rs`). A plain prompt calls the provider again, and a tool with a side effect runs again. That is already a weakness for jobs resumed after an approval, independent of batching.
- **Nothing lets a job wait without holding its worker.** A lease is 60 seconds and never renewed, so a job sleeping for hours would be leased again by another worker.

## The design

```corvid
prompt classify(ticket: Ticket) -> Category:
    with batch
    "Classify this support ticket: {ticket.text}"

agent overnight(tickets: List<Ticket>) -> Int:
    sorted = 0
    for ticket in tickets:
        category = classify(ticket)
        saved = Ticket.save(Ticket { category: Some(category), ..ticket })
        sorted = sorted + 1
    return sorted
```

Run as a durable job (`corvid jobs enqueue overnight`, or a route that enqueues it), each `classify` call goes to the provider's batch API; the job waits, freeing its worker; when the answer arrives the job runs again from the start, every call it already made served from its journal, and continues past the answered prompt.

- **Every model and tool call in a durable job is journaled** by its identity and occurrence, the label the function-calling journal already uses. Running the job again serves each recorded result instead of calling again, so a resumed job never repeats a paid call or a side effect. This is the foundation, and it makes resuming after an approval safe too.
- **A batch call is a recorded intent before it is a request.** The job records the intent, submits with the intent's key as the provider's custom id, records the provider's batch id, then waits. If the job stops between the intent and the batch id, the next run finds the batch by its custom id instead of submitting again: a batch is never paid for twice.
- **The job waits in a new state, `provider_wait`,** with its lease released and `next_run_ms` set to the next poll. The worker that leases it next polls the provider: still running, it waits again; answered, the answer is journaled and the job runs on; failed, the prompt fails as any prompt does, with the provider's reason.
- **Outside a durable job, `with batch` is refused by name** when the prompt is called: an interactive run cannot wait hours. The checker cannot know where an agent will run, so this is a run-time refusal, worded with the fix (`corvid jobs enqueue`).
- **The price is the batch price.** A model's declaration can say what a batch token costs (`batch_input_cost_per_million`, `batch_output_cost_per_million`, as cache prices are); without them a batch call is charged the ordinary price, which can only over-count. `@budget` covers it as any prompt.
- **The receipt (frontend's answer to item 14):** a route that enqueues the job answers promptly with its receipt; the job's status reads `queued`, `running`, `waiting on the provider` (with the provider's count when it reports one), `succeeded` or `failed`; reopening the receipt reads the job, never submits again; the same status is offered to an authorized assistant.
- **Trace and replay:** the batch call is traced as a model call with the batch id, and a replay serves its recorded answer, as every model call.

## Across the tiers

- **Backend:** one word on a prompt halves its price for work that can wait; the job journal makes every durable job safe to resume.
- **Frontend:** a receipt and a status a page can reopen; no polling code of its own.
- **AI:** an authorized assistant can start a batch job through a declared action and read its status, never resubmit it.

## Alternatives considered

- **Suspend the interpreter mid-body and store its state.** Exact, but a serialized interpreter is a format to keep stable across releases, and resuming by re-running with a journal already exists and gives the same guarantee.
- **Renew the lease while waiting.** Keeps a worker busy for hours per waiting job; a waiting job should cost nothing.
- **Batch several calls into one provider batch.** Fewer requests, but the first version keeps one call per batch, which already gets the price; grouping is a later step.

## Steps

- [x] BR-1 (2026-12-01). Journal every model and tool call in a durable job, and serve it when the job runs again, so a resumed job repeats nothing.
  - In the runtime, at the one place each model call and each tool call passes, beside the replay check: `call/<kind>/<fingerprint>/<occurrence>`, recorded as a `call_result` checkpoint, which uses none of a loop's allowance.
  - One layer per call: a function-calling prompt journals its own turns and functions, so its requests (which carry a tool turn) and the calls inside its functions (run inside `already_journaled`) are left out.
  - Never journaled: secret reads and random tokens, and replays.
  - A streamed prompt is journaled whole when its stream ends, with its chunk boundaries, and served in the same chunks (2026-12-01); a stream that fails part-way records nothing.
- [x] BR-2 (2026-12-01). A job waits with its lease released and runs again at its time.
  - The state is `provider_wait`, named for what the job waits on, not for batches alone: any call that answers later can use it. A call ends the run with `RuntimeError::JobWaiting { until_ms, reason }`; the worker releases the lease (`wait_leased`), sets `next_run_ms`, and leaves the attempt count unchanged, because waiting is not failing.
  - When it runs again, its journal serves every call it already made, so the calls before the wait are not repeated.
  - `corvid jobs explain` reads the waiting job's reason and time.
- [x] BR-3 (2026-12-01). `with batch`: the intent, the provider submit and poll (OpenAI, Anthropic), the refusal outside a job, the batch price. Built in three parts:
  - [x] BR-3a (2026-12-01). The language and the runtime's steps, with a test provider. Native and WebAssembly builds refuse `with batch` by name for now (filed); the contract's cost bound uses the batch prices too (2026-12-01).
    - `with batch` is parsed beside `with provider_cache` and lowered onto the prompt.
    - The checker refuses it, by name, on a prompt that streams (a batch answers whole, hours later) or that calls functions (each function turn would be another batch; filed as a widening).
    - The model fields `batch_input_cost_per_million` and `batch_output_cost_per_million` are declared together or not at all. Without them a batch call is charged the ordinary price, which can only over-count; the contract's cost bound uses the batch price when declared.
    - The runtime refuses `with batch` outside a durable job, naming `corvid jobs enqueue`, and refuses a provider with no batch API by name, never falling back to an ordinary call at the ordinary price.
    - In a job, each step is a checkpoint under the call's journal label: the intent (its custom id, derived from the job and the label), then the provider's batch id. A run that finds the batch still running ends with `JobWaiting`, so the job waits as BR-2 built, checking again after 1, 2, 4 and then every 10 minutes. These are poll times, which cost nothing; they are not a consequential policy. A run that finds the answer journals it, and the prompt returns it as any model call does, traced as a model call with the batch id and charged at the batch price.
    - A provider adapter offers `submit_batch`, `find_batch` and `check_batch`. The test provider implements them, so the whole path is tested without a network.
  - [x] BR-3b (2026-12-01). OpenAI Batch: the request is uploaded as a one-line JSONL file and the batch is created with the custom id in its metadata. A job that stopped between the intent and the batch id finds its batch by that metadata, never submitting again.
  - [x] BR-3c (2026-12-01). Anthropic Message Batches. A submission the provider certainly refused (a client error other than a timeout or a conflict) is `BatchNotSubmitted` and is submitted again on the next run, for both providers. Its list of batches cannot be searched by custom id. So a job that stopped between the intent and the batch id is refused by name ("the batch may have been submitted; check the provider's console"), never submitted again. A batch is never paid for twice, at the cost of asking a person in that rare case.
- [x] BR-4 (2026-12-01). The receipt and status through `corvid serve`, for a page and an assistant: [durable action runs](durable-action-runs.md) DR-1 to DR-3.

## BR-5: native and WebAssembly builds

Added 2026-12-03 by the Mac session, which Desktop handed the roadmap item "Native and WebAssembly builds run `with batch` prompts" (launch track item 13). Today both builds refuse a program with a `with batch` prompt when it is compiled, so the whole program falls back to the interpreter, even when the batch prompt is reached only from a durable job.

- **Native: the runtime's batch path, unchanged.** A native prompt call already enters the runtime through `corvid_prompt_call_typed`. It gains a `batch` argument, and a batch call takes the path the interpreter takes: `batch_adapter`, the intent journal, submit, find and check. The refusals are therefore the interpreter's own, worded the same: outside a durable job (`BatchOutsideDurableJob`, naming `corvid jobs enqueue`) and to a provider with no batch API (`BatchUnsupported`).
- **What this gains.** A program whose durable agents send `with batch` now builds natively for everything else, instead of falling back to the interpreter as a whole. A native run that reaches a batch prompt outside a job stops with the interpreter's message.
- **What it does not gain yet: a native durable job.** Durable jobs run on the interpreter's worker (`corvid jobs`, `corvid serve`). A native binary is never inside one, so it can never wait hours for a batch. That is a separate, larger item, "Native durable jobs", filed on the roadmap; when it lands, a native job waits for its batch through this same path with no change here.
- **WebAssembly: the host runs the batch, by name.** A wasm prompt is a synchronous host import, and a page cannot wait hours, so the module cannot run a batch itself. A `with batch` prompt imports from its own namespace, `batchPrompts.<name>`, rather than `prompts.<name>`. The manifest gives its import the kind `"batch prompt"`, and the TypeScript declarations type it under `batchPrompts`, apart from ordinary prompts. A host that does not provide `batchPrompts.<name>` fails the call naming it. The call is never sent as an ordinary prompt at the ordinary price, because the host must opt in to running batches, typically a server-side worker.

**Alternatives considered:**
- *Native code waiting in-process, polling for hours.* No job is needed, but it holds a process and its memory for hours. A crash loses the batch's place, so it may be paid for twice: the failure the journal exists to prevent.
- *WebAssembly batch prompts through `prompts.<name>` with a flag argument.* It is one namespace, but an existing host's prompt function would receive the call and send it as an ordinary request, silently, at the ordinary price.

**Across the tiers:** the backend runs one batch implementation everywhere it runs. The frontend sees a batch prompt in the wasm manifest and types, so a page can tell that it needs a worker. An assistant still reaches a batch prompt only through a declared durable action, whose receipt (BR-4) it already reads.

- [x] BR-5a (2026-12-03). Native: `batch` on the prompt export, native ability allowing batch prompts, and parity tests for the refusal outside a job and for a program whose batch prompt is not reached. Native replay of a durable job's batch answer waits on native durable jobs, filed below.
- [x] BR-5b (2026-12-03). WebAssembly: the `batchPrompts` namespace, the manifest kind and the types. Test: the loader calls only `batchPrompts.<name>` for a batch prompt and fails by name without it, while ordinary prompts keep `prompts.<name>`.

## Not in scope

- Grouping calls into one provider batch; Gemini's batch mode; streaming answers from a batch.

## BR-6: a batch prompt that calls functions (2026-12-03)

A prompt that calls functions is a conversation: the model asks for function calls, the program runs them, and the model answers from their results. Sent `with batch`, each model turn is its own batch:

- The turn's label is its place in the prompt's conversation, `<conversation>/turn<n>`. Its custom id comes from that label, as any batch call's does, so each turn has its own id, and no turn is submitted twice.
- The job waits for each turn as for any batch call. The functions a turn asks for run when its answer arrives, and their results are committed to the conversation journal, so a job that runs again serves every finished turn and function from the journal.
- The provider must answer with function calls. OpenAI does: its batch answer is read through the same `completion_answer` as a live call. Anthropic does too since 2026-12-03 (`anthropic_tools`): a turn's definitions become Anthropic tools, the history becomes `tool_use` and `tool_result` blocks, and a `tool_use` answer is read back into the shared shape, live and through Message Batches alike. A provider that cannot is refused by name before anything is sent.
- A prompt of N turns waits N times, at least about a minute each, which suits overnight work.

Alternatives considered: grouping all turns into one batch (impossible, since each turn depends on the last one's answer); running the function turns live and only the final turn as a batch (that pays the ordinary price for every turn but the last, which defeats `with batch`).
