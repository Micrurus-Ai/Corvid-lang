# Batch requests: `with batch`

**Status:** proposed 2026-12-01. The syntax, `with batch` on a prompt, was agreed in review item 14; frontend's answer sets the receipt it needs. This proposal is how to build it safely.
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
- [ ] BR-3. `with batch`: the intent, the provider submit and poll (OpenAI, Anthropic), the refusal outside a job, the batch price.
- [ ] BR-4. The receipt and status through `corvid serve`, for a page and an assistant.

## Not in scope

- Grouping calls into one provider batch; Gemini's batch mode; streaming answers from a batch.
