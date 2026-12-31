# Prompts

## What a prompt is

A prompt is a function whose body is a single string template, whose
return type is a typed value (or an `Option<T>` / `Result<T,E>` if
the parse might fail), and whose effect row carries the LLM call's
cost, latency, and confidence.

```corvid
effect llm_call:
    cost: $0.005
    latency: medium
    confidence: 0.9

prompt summarize(text: String) -> String uses llm_call:
    "Summarize the following in one sentence: {text}"
```

## How interpolation works

The body is one template string. Parameters interpolate with
`{param}` — any declared parameter, not just strings. Non-string
values render as their JSON form, so an `Int` parameter needs no
conversion. A `String` is written as JSON text too, inside double
quotes: `{title}` holding Dune reads `"Dune"` in what the model is
asked. So put no quotes of your own round a placeholder: `"{title}"`
would read `""Dune""`. A `Decimal` is in quotes as well, because its
JSON form is text, so that no digit is lost: `{amount}` holding 12.50
reads `"12.50"`. An `Int` and a `Float` are bare. When a recorded answer does not match, the
message shows the exact text that was asked. A number in a template:

```corvid
effect llm_call:
    cost: $0.005
    latency: medium
    confidence: 0.9

prompt classify_priority(score: Int) -> String uses llm_call:
    "The urgency score is {score}. Reply with one word: low, medium, or high."
```

The body is a template, not an expression — `"Score is " + score`
is not a prompt body. Everything the model should see goes inside
the one template string.

A brace that names no parameter is sent as written, so a JSON example
in the instructions reaches the model unchanged. A brace that is a near
miss of a parameter's name is a compile error instead, because it is
almost always a typo the model would otherwise be sent:

```text
error[E0262]: prompt `summarize` has no parameter `artcle`; did you mean `article`?
```

A near miss differs from a parameter's name only in letter case, or is
at most two edits away from it (one for a name of three letters or
fewer). An edit is one inserted, deleted or changed letter, or two
neighbouring letters swapped.

## Typed return values

```corvid
effect llm_call:
    cost: $0.005
    latency: medium
    confidence: 0.9

type Decision:
    refund: Bool
    reason: String

prompt decide(ticket: String) -> Decision uses llm_call:
    "Given this support ticket: {ticket} — decide whether to refund. Reply as JSON with fields refund and reason."
```

The runtime derives a JSON schema from the `Decision` type, sends it
with the request (schema-constrained decoding on providers that
support it), and parses the response into a `Decision` value. Parse
failure is a typed error, not a panic.

In native code, the compiler writes a decoder for each struct when
it builds the program.

## Multi-message prompts

Role blocks give a prompt a real message structure — `system:`
sets behavior, `user:` (and `assistant:`, for few-shot pairs)
carry the conversation. Each block's template interpolates
`{param}` exactly like the single-template form, and each provider
receives its native shape (Anthropic: top-level `system` +
messages array; OpenAI: role-tagged array; Gemini:
`systemInstruction` + contents). At least one non-`system` message
is required. The example below pairs a system instruction with a user message.

```corvid
effect llm_call:
    cost: $0.01
    reversible: true

prompt ask(question: String) -> String uses llm_call:
    system: "You are a careful, terse assistant."
    user: "{question}"

agent main(q: String) -> String:
    return ask(q)
```

## Conversation history

A parameter typed `List<AiMessage>` IS the history surface — no new
syntax. Its messages splice between the declaration's `system:`
blocks and the current turn, in list order (compiled in CI):

```corvid
effect llm_call:
    cost: $0.01
    reversible: true

type AiMessage:
    role: String
    content: String

prompt chat(history: List<AiMessage>, question: String) -> String uses llm_call:
    system: "You are a careful assistant."
    user: "{question}"

agent converse() -> String:
    turns = [
        AiMessage("user", "What is Corvid?"),
        AiMessage("assistant", "An AI-native language."),
    ]
    return chat(turns, "Who makes it?")
```

Rules: one history parameter per prompt; `{history}` in a template
is a compile error (history splices structurally — interpolating it
as JSON is almost always a bug); roles are validated at dispatch
(`system` / `user` / `assistant`). The history list rides the trace
as an ordinary argument, so replay matching is exact.

**Context windows.** Declare `context_window: N` on a model and the
runtime drops history messages OLDEST-FIRST — whole messages, never
split, never the system blocks or the current turn — until the
request fits `N` minus the completion reserve (`max_tokens` or its
default estimate). Truncation is a pure function of its inputs, so
a replayed run truncates identically. If the request still doesn't
fit with all history dropped, the call fails with a typed error
instead of a silent provider rejection. Full design:
`docs/meta/46c-conversation-history-design.md`.

## Sampling parameters

`temperature`, `top_p`, and `max_tokens` live in two places, with a
clear precedence (compiled in CI):

```corvid
model precise:
    capability: expert
    temperature: 0.1
    top_p: 0.9
    max_tokens: 512

prompt classify(text: String) -> String:
    route:
        true -> precise
    with temperature 0.7
    "Classify {text}"
```

The model declaration sets the model's defaults; a per-prompt
`with temperature 0.7` overrides them for that prompt only, and
`with max_tokens 200` bounds its answer, whether it returns a value or
a stream; a stream is also checked as it arrives.
Anything left unset falls through to the provider's default. The
resolved values ride the request to all four provider adapters and
are recorded in the trace's `llm_call` event, so a replayed run
documents exactly which sampling produced the recorded response.
Ranges are compile-checked: temperature 0..=2, top_p 0..=1,
max_tokens a positive integer.

A call's `max_tokens` is also what `@budget` counts for its answer, by
the same rule: the prompt's own when it sets one, even where the
model's is smaller, else the limit of the model the call goes to. So a
model that declares `max_tokens` bounds the answers of every prompt
routed to it, and no prompt has to repeat it. A prompt that can go to
one of several models is counted at the dearest of them, each at its
own limit and price. If one of them declares no limit and neither does
the prompt, the bound is unknown and warning `W0252` names that model.
A model declared in a module you import is counted by its price and its
limit, as one in your own file is.
A prompt with no routing clause runs on the deployment's default model,
and its request carries only a limit the prompt sets.

## Model routing

Routing is declarative — the policy reads in one line, and every
form composes with `@budget` (the checker multiplies worst-case cost
by the number of model calls a clause can make):

```corvid
model cheap:
    capability: basic

model expert:
    capability: expert

prompt classify(q: String) -> String:
    progressive:
        cheap below 0.95
        expert
    "Classify {q}"
```

`progressive:` tries stages in order — here `cheap` first, escalating
to `expert` whenever the observed confidence lands below `0.95`. The
final stage is the terminal fallback. Worst case both stages run, so
a `@budget` covering this call must cover both.

The other routing forms share the shape: `route:` picks a model by
guard expression, `ensemble [a, b, c] vote majority` fires members
concurrently and votes (optionally weighting by calibration accuracy,
with a disagreement-escalation fallback), `rollout` sends a
percentage of calls to a variant for A/B comparison, and
`adversarial` runs propose / challenge / adjudicate across three
models. Ensembles cost every member; adversarial costs what its three
stage prompts cost, each with its own model, limit and input. The budget
checker counts all of them.

## Judged output guards

`with judged` puts an LLM judge between every output and your
program:

```corvid-fragment
prompt summarize(text: String) -> String uses llm_call:
    with judged "contains no personally identifying information" min 0.9
    "Summarize {text}"
```

Every decoded output is scored against the criteria (0.0–1.0); a
score below `min` fails the call with an error naming the score,
threshold, and criteria — never a silent pass, and judge transport
failures error too. The judge call is an ordinary LLM call: traced,
cost-accounted (the budget checker counts one extra call per
attempt), and replay-substituted. Guards compose with `with repair
N` — a below-threshold output re-asks with the judge's verdict, so
guarded outputs heal until they pass. The re-ask tells the model a
judge refused its answer ("A judge refused it: ...") and gives the
score, the floor and the criteria; it never says the answer failed
schema validation. It is the same judge that
powers `assert judged` in evals: one scoring contract from tests to
production.

## Structured-output repair

`with repair N` turns schema violations into bounded self-repair:
when a typed prompt's response fails decode, the runtime re-asks —
appending the failed response and the exact validation error — up
to N extra attempts. Every attempt is a fully traced LLM call, so
a replayed run reproduces the exact repair sequence; failed
attempts still cost, and the accumulated cost lands on the final
result, so `@budget` sees the truth:

```corvid-fragment
prompt classify(text: String) -> Verdict uses llm_call:
    with repair 2
    "Classify {text}"
```

If every attempt fails, the ORIGINAL typed decode error surfaces —
repair never converts a hard failure into a silent wrong answer.
Repair also heals FIELD REFINEMENTS (`age: Int where between(0,
150)` — see the types chapter): a structurally valid but
out-of-range value re-asks with the exact violation.

Repair composes with `@budget`: the static worst-case cost of a
`with repair N` prompt is `(1 + N) x` its per-call cost — the checker
counts every re-ask the runtime might make, so a budget that verifies
can never be exceeded by repair attempts.

## An answer that chooses what happens

A prompt can return a `choice`, and the program then does what the answer says. The model cannot answer outside the options, and `match` makes the program handle each one:

```corvid
choice Lamp:
    Off
    On

choice Step:
    Switch(to: Lamp)
    Say(text: String)

prompt next_step(request: String, lamp: Lamp) -> Step:
    """
    The lamp is {lamp}. A person asks: {request}
    Answer with one step: Switch the lamp, or Say a short reply.
    """

calc label(lamp: Lamp) -> String:
    return "on" if lamp == On else "off"

agent carry_out(request: String, lamp: Lamp) -> String:
    step = try Some(next_step(request, lamp)) else None
    return match step:
        Some(Switch(to)) -> "The lamp is now " + label(to)
        Some(Say(text)) -> text
        None -> "The model could not answer"
```

The board made by `corvid new board` uses this for its one composer: the model is given the message and the board (its cards and the selected one) as typed data and answers `Plan(goal: String)`, `Add(card: NewCard)`, `Move(moves: List<CardMove>)` or `Say(text: String)`. Each step is carried out by the action a button or a program would call: each move by `move_card`, the action the cards' buttons post to, so one sentence can move several cards.

## Provider routing

Which LLM serves the prompt is decided by the typed model-routing
substrate at deploy time, not by hardcoding the provider in the
prompt body. See
[`docs/internals/effect-spec/13-model-substrate-shipped.md`](https://github.com/Micrurus-Ai/Corvid-lang/blob/main/docs/internals/effect-spec/13-model-substrate-shipped.md).

## Provider prompt caching

A prompt with long, unchanging instructions can let the provider keep them
in its prompt cache, so later calls read them instead of sending them again,
which is cheaper and faster:

```corvid
prompt brief(notes: String) -> String:
    with provider_cache
    system: "You write in the house style: short sentences, no jargon, one idea per line."
    user: "Summarize: {notes}"
```

- The cached part is the prompt's fixed text: its `system:` messages, or,
  for a prompt with one template, the text before the first placeholder.
- It is declared, never assumed, because the provider keeps that text for a
  while. A prompt with no fixed text, or one routed to a local model, is a
  compile error (`E0248`).
- Anthropic caches only what is marked, and only from about 1,024 tokens.
  OpenAI and Gemini 2.5 cache long prompts on their own, declared or not.
- Every call records the prompt tokens the provider read from and wrote to its
  cache, in the usage ledger and the trace's `llm.usage` event.
- A priced model can add its cache prices beside its others,
  `cache_read_cost_per_million` and `cache_write_cost_per_million`, and
  cache reads and writes are then charged at those prices. A read with no
  price is charged the input price, which can only over-count.
- A write has no default, because a provider may charge more for one than for
  an ordinary token. Caching a prompt to a priced model with no
  `cache_write_cost_per_million` is a compile error (`E0254`), and a price
  only `corvid.toml` gives is checked the same way before the call.

## Batch requests

Work that can wait can be sent to a provider's batch API, which answers within
hours at about half the price:

```corvid
model fast:
    provider: openai
    name: "gpt-4o-mini"
    input_cost_per_million: $0.15
    output_cost_per_million: $0.60
    batch_input_cost_per_million: $0.075
    batch_output_cost_per_million: $0.30

prompt classify(ticket: String) -> String:
    route:
        _ -> fast
    with batch
    "Classify this support ticket: {ticket}"

agent overnight(ticket: String) -> String:
    return classify(ticket)
```

- A batch prompt runs in a durable job (`corvid jobs enqueue overnight`). The
  job records that it is about to submit, submits, records the provider's
  batch id, and waits without holding a worker. Each later run checks the
  batch, and the run that finds the answer carries on past the prompt. Every
  call the job made before is served from its journal, not made again.
- A batch is never paid for twice. A job that stopped after submitting finds
  its batch again by the custom id it submitted under, and does not submit
  again.
- Called outside a durable job, a batch prompt is refused by name, because
  only a job can wait hours for it. A provider with no batch API is refused
  too. Neither is ever sent as an ordinary call at the ordinary price.
- A compiled binary runs inside a durable job when `CORVID_JOB_QUEUE` names
  the queue's database and `CORVID_JOB_ID` the job. It journals its calls in
  the same rows the interpreter's worker uses, so either one is served what
  the other already paid for. A run that waits for a batch prints no result.
  It writes `{"outcome": "wait", "until_ms", "reason"}` to the file named by
  `CORVID_JOB_OUTCOME`, or to standard error when that is unset, and
  exits with status 75. Naming only one of the two variables, or a queue
  that cannot be opened, stops the binary before it starts. With
  `[jobs] run = "native"` in `corvid.toml`, `corvid jobs run` builds the
  program's job runner (`corvid build --target=jobs`) and runs each job this
  way, one process per job ([job runners](../reference/cli.md#job-runners)).
  `corvid schedule run` follows the same setting; `corvid serve` still runs its jobs on the
  interpreter.
- A prompt that calls functions sends each model turn as its own batch: the job
  waits for the turn's answer, runs the functions it asks for, journals their
  results, then sends the next turn. Each turn has its own custom id, so none is
  paid for twice. OpenAI and Anthropic both answer with function calls, through
  OpenAI Batch and Message Batches; a provider that cannot is refused by name.
- A prompt that streams, makes several model calls per call (`progressive`,
  `ensemble`, `adversarial`), or is routed to a local model is a compile error
  (`E0260`).
- A batch call is charged at `batch_input_cost_per_million` and
  `batch_output_cost_per_million` when the model declares them (both or
  neither), and at the ordinary prices otherwise, which can only over-count.
- OpenAI models go through the OpenAI Batch API, and Anthropic models through
  Message Batches. A batch prompt to another provider is refused as having no
  batch API.
- A submission the provider turned down (a rate limit, a bad request) sent
  nothing, so the next run tries again. Anthropic's batches cannot be looked up
  by their request's id. So if an Anthropic submission ends without a clear
  answer (a server error, a dropped connection), the job is refused by name,
  naming the request to look for in the Anthropic console, rather than risk
  paying twice.
- For now the interpreter runs batch prompts. Native and WebAssembly builds
  refuse them by name.

## Budgets

A prompt's `cost` dimension flows into the enclosing agent's budget.
A prompt that runs ten times in a loop counts ten times.

That is the compile-time half: the worst case the checker adds up. At
run time a `@budget` holds the actual spend, and a model call's actual
spend comes from the model's price, written per million tokens as the
provider publishes it:

```corvid
model fast:
    provider: openai
    name: "gpt-4o-mini"
    input_cost_per_million: $0.15
    output_cost_per_million: $0.60

prompt summarize(text: String) -> String:
    route:
        true -> fast
    "Summarize {text}"

@budget($0.05)
agent brief(text: String) -> String:
    return summarize(text)
```

- Every call to `fast` costs its prompt tokens times the input price,
  plus its completion tokens times the output price. The interpreter
  and a compiled binary price it the same way, so the budget, the
  usage ledger and lineage agree.
- A `@budget` only holds calls it can price. A budgeted agent that can
  reach a model whose provider bills per token, with no price, does not
  compile (`E0256`). A budgeted call to such a model chosen at run time,
  through `CORVID_MODEL`, is refused before it is sent. Ollama bills
  nothing; for a free model on any other provider, declare `$0`.
- Give both prices or neither. The old per-token `cost_per_token_in`
  and `cost_per_token_out` no longer compile; the error gives the
  amount to write.
- A `corvid.toml` entry overrides the price for a deployment, with the
  same two fields:

  ```toml
  [llm.models.fast]
  input_cost_per_million = "$0.15"
  output_cost_per_million = "$0.60"
  ```

  `corvid run`, `corvid serve` and the other commands read it from the
  program's project. A compiled binary reads the `corvid.toml` beside
  it, which `corvid build` copies there, and never one near the
  directory it is started in. It starts only with the file it was built
  with: one that another build, or an edit, put there after it stops it
  at start, naming the file, so its budget is never counted with prices
  it was not built with. `CORVID_CONFIG=<file>` names another file,
  which is taken as it is; a named file that is missing or broken stops
  the program at start, naming it, and is never priced as if it were
  absent.

## Failover

A call to a model whose provider fails moves to another model only when the
model's `corvid.toml` entry says so, in order:

```toml
[llm.models.openai_fast]
provider = "openai"
privacy_tier = "hosted"
fall_back_to = ["anthropic_deep"]
```

- Without `fall_back_to`, a failed call fails. Where a person's prompt goes
  and what it costs is the author's choice, so it never moves on its own.
- A fallback must keep what the model declares it needs: its capability,
  output format, privacy tier, jurisdiction, features and context. One that
  does not, or that names no model, is refused when `corvid.toml` is read,
  naming what it breaks.
- Each move is traced as `llm.provider_failover`. The models are tried in
  the order written, each once, and a fallback's own fallbacks are not
  followed. A call that failed is not charged; the answer is charged at the
  price of the model that gave it.
- `@budget` counts the move: while compiling, a call is counted at the
  dearest model it can reach, at the prices your project's `corvid.toml`
  gives, so a budget its fallback could pass does not compile. The compiler
  sees only that file. A deployment that runs with another one
  (`CORVID_CONFIG`) is held by the budget while the program runs, and its
  server works the published bound out again when it starts, from the file
  it runs with. The contract's `models` list says which prices and fallbacks
  its bounds were worked out from.
- A streamed prompt and a `with batch` call do not move: the call fails. A
  streamed prompt is still counted as if it could.

## Replay

Every prompt invocation is recorded with input, output, model,
latency, and cost. `corvid replay` reproduces the run from the
recording without hitting the provider. `corvid eval --swap-model`
re-runs the prompt against a different model and diffs the result
against the baseline.

### Switching a typed prompt between local providers

```corvid
effect model_call:
    cost: 1.0

type Decision:
    urgent: Bool
    reason: String

prompt classify(text: String) -> Decision uses model_call:
    system: "Classify the message."
    user: "{text}"

agent main() -> Bool:
    decision = classify("The parcel is late.")
    return decision.urgent
```

For Ollama, set `CORVID_MODEL=ollama:local-model` and `OLLAMA_BASE_URL` to the running server. An Ollama embedding model is called there too. For an OpenAI-compatible server, set `CORVID_MODEL=openai-compat:http://127.0.0.1:8080/v1:local-model` and, if needed, `OPENAI_COMPAT_API_KEY`. Replace `local-model` with the model name served at that address. Run `corvid run --target interp src/main.cor` in either configuration. Both adapters send the system and user messages and the record schema. Corvid checks the returned fields before making the record available to the caller.

### Serving generated text as it arrives

```corvid
prompt answer(question: String) -> Stream<String>:
    with max_tokens 200
    "{question}"

traces: none

server answers:
    timeout: 30s
    route GET "/answer/{question}" -> json Stream<String>:
        return try answer(path.question) timeout 700 on error retry 2 times backoff linear 1
```

With an OpenAI-compatible streaming provider, the client can consume server-sent events while generation continues. The 700 ms deadline applies to starting each attempt and receiving the first chunk. A setup error can trigger a retry. A provider disconnect after text has been delivered ends that stream with an error. Closing the consumer connection cancels the pending generation. Corvid estimates token use as text arrives and checks the provider's final completion-token count against `max_tokens`.

### A stream of typed items

```corvid
type Issue:
    line: Int
    message: String

prompt review(code: String) -> Stream<Issue>:
    "List the problems in this code: {code}"

agent problems(code: String) -> List<Issue>:
    found: List<Issue> = []
    for issue in review(code):
        found.append(issue)
    return found
```

A `Stream<T>` prompt answers any number of items, zero included. The model is asked for every item as `{"items": [T, ...]}`, and the stream yields each item in order, held to `T` as a whole typed answer is. A prompt that means exactly one value should return `T`, not `Stream<T>`. `Stream<Partial<T>>` is different: it streams snapshots of one value while the model writes it.

Each item arrives as soon as its text is complete, while the model is still writing the rest. That works on OpenAI, Anthropic, Gemini, Ollama and a local model imported with `import model`. A failure part-way, such as a dropped connection or an item that is not an `Issue`, ends the stream there, after the items already delivered. A prompt that has to judge the whole answer gets its items when the answer ends instead. That covers `with repair`, `cites ... strictly`, `with judged`, `calibrated`, a dispatch clause such as `route:`, and anything grounded, because an item already delivered cannot be taken back.

### Passing a Corvid function to a prompt

```corvid
calc add(left: Int, right: Int) -> Int:
    return left + right

prompt answer(question: String, calculate: (Int, Int) -> Int) -> String:
    "{question}"

agent main() -> String:
    return answer("What is 17 plus 25?", add)
```

Select an OpenAI-compatible provider with function calling enabled, or an Anthropic model, and run the file with `corvid run`. The provider sees a function named `calculate` with integer arguments named `left` and `right`. Corvid checks every call in a batch before invoking the supplied functions, then returns each result with its original call ID. The prompt returns the provider's final text. A conversation allows up to eight function calls and reserves a final model turn.

Durable jobs use capture-free functions for this form: a lambda may not read a value from around it. Once a worker checkpoints a tool result, its replacement can reuse that result when continuing the conversation. The conversation is named by each function's source text, so a job `corvid run` started can be finished by a built program, and the other way round. Changing a function's text, or the text of any function it calls, starts its conversation again. If your function changes an external system, give that operation an idempotency key to handle interruption between the external write and the checkpoint.

### Passing an image to a prompt

```corvid
import "std:io" use PromptImage, io_read_image

type Caption:
    label: String

prompt describe(photo: PromptImage) -> Caption:
    "Describe {photo} in one sentence."

agent caption_file(path: String) -> Result<String, String>:
    photo = io_read_image(path)?
    caption = describe(photo)
    return Ok(caption.label)
```

Configure the project's I/O root and select a model that accepts images. Paths passed to `io_read_image` resolve under that root. Corvid checks the file signature for PNG or JPEG and accepts up to 8 MiB per file. The provider receives the image as a media part in the user message.

A picture may be left out, and a prompt can take several:

```corvid
import "std:io" use PromptImage

prompt report(problem: String, photo: Option<PromptImage>) -> String:
    "Write up {problem}. Photo, if there is one: {photo}."

prompt compare(rooms: List<PromptImage> where len_between(2, 4)) -> String:
    "Which of these rooms is the brightest? {rooms}"
```

`Some` sends its picture and `None` sends none. A list sends each of its pictures, in order. In the text around them, `[image]` stands where a picture is, `null` where one was left out, and `[image], [image]` for a list of two. An image inside a record of your own is not sent as a picture: the record goes in the text, with the whole file in it. Pass the image as a parameter of its own.

#### What an image counts for in a budget

A provider shrinks a large image to fit its limit, so one image on a given model can only take so many tokens. Corvid counts every image at that most, the model's ceiling, never at a typical size, so a budget that holds by the count holds for any image:

- `@budget` adds each image's ceiling to the worst case it checks at compile time, at the model's input price. The text around it counts `[image]` where the template places the picture. An image that may be left out counts as one that is sent, and a list counts the most its `where len_between(...)` allows; a list with no such rule has no worst case, and the report says so.
- The interpreter and a built program count an image at the same ceiling when they choose a model and estimate a call.
- A model has a ceiling when it is declared with `provider: anthropic` or `provider: openai` and a `name:` that provider lists. A Claude model counts 1,568 tokens per image before Claude 4.7 and 4,784 from Claude 4.7 on. An OpenAI model counts by its family's rule at the detail Corvid sends (`auto`): from 1,190 for `gpt-5.1` to 73,800 for `gpt-4.1-nano`.
- These numbers come from Anthropic's vision page and OpenAI's images and vision guide, read on 2026-12-28. Every family and its figure is in `crates/corvid-ast/src/image_ceiling.rs`, the one table all of the above reads. After each call the runtime checks the provider's own count against the ceilings, and says so on standard error if a provider counted more.
- A model with no published ceiling (another provider, or a family the table does not list) leaves an image's worst case unknown. Such a budget is not checked at compile time; it is held at run time against what each call actually cost. Stating a model's own ceiling in its declaration is not built yet.

### Reading a page selected by the user

```corvid
import "std:browser" use browser_open_scoped, browser_click, browser_read_text, browser_capture, browser_close

agent main() -> String:
    browser_open_scoped(800, 600)
    browser_click("Update")
    status = browser_read_text("#status")
    browser_capture()
    browser_close()
    return status
```

Set `CORVID_BROWSER_URL` to the page to open, then execute the program with `corvid run`. The example expects a button named Update and a status element with ID `status`. The host supplies Python with Playwright and a Chromium browser. Select the Python executable with `CORVID_BROWSER_PYTHON` and the Chromium channel with `CORVID_BROWSER_CHANNEL` (Edge by default on Windows).

The viewport width and height each accept 100 to 4096 pixels. Clicking uses the button's accessible name. Reading uses a CSS selector. The scoped session blocks cross-origin HTTP requests, HTTP redirects and WebSockets. `browser_capture()` returns the PNG path. Set `CORVID_BROWSER_EVIDENCE_DIR` inside the I/O root to pass captures to `io_read_image`. Closing the session discards its browser context. Opening another starts with fresh page state.
