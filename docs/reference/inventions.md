# Corvid Inventions

Corvid is a general-purpose language with AI built into the compiler. These are
the shipped language ideas that make it different from Python libraries,
TypeScript frameworks, and ordinary model SDKs.

This page is intentionally independent of build instructions. It answers one
question: what can Corvid express as a language that other ecosystems usually
express as runtime glue?

## 1. Safety At Compile Time

### Approve Before Dangerous

<!-- corvid-context receipt
type Receipt:
    id: String
-->

```corvid in receipt
tool issue_refund(id: String) -> Receipt dangerous

agent refund(id: String) -> Receipt:
    approve IssueRefund(id)
    return issue_refund(id)
```

Corvid makes irreversible authority visible. A dangerous tool call without a
prior `approve` boundary is rejected by the compiler.

Why it is unique: ordinary languages can only ask a library to remember whether
approval happened. Corvid makes the boundary part of the program's static
contract.

### Dimensional Effects

```corvid
effect llm_call:
    cost: $0.05
    trust: autonomous
    reversible: true

prompt summarize(text: String) -> String uses llm_call:
    "Summarize {text}"
```

Effects in Corvid are structured dimensions, not flat labels. Cost, trust,
reversibility, data, latency, confidence, and custom dimensions compose through
declared algebra.

Why it is unique: AI applications carry money, trust, privacy, reversibility,
and confidence through the same workflow. Corvid lets the compiler reason about
those dimensions together.

### Grounded<T>

```corvid
effect retrieval:
    data: grounded

tool fetch_doc(id: String) -> Grounded<String> uses retrieval

agent answer(id: String) -> Grounded<String>:
    return fetch_doc(id)
```

`Grounded<T>` means a value must be connected to retrieval provenance. The
compiler rejects grounded returns that have no grounded source.

Why it is unique: grounding is usually a prompt convention or a RAG library
habit. Corvid makes it a type.

### Strict Citations

```corvid
prompt answer(ctx: Grounded<String>) -> Grounded<String>:
    cites ctx strictly
    "Answer from {ctx}"
```

A prompt can require citations to a specific grounded parameter. The compiler
checks the parameter's grounded type; runtime checks the model response.

Why it is unique: the citation requirement is not just text inside the prompt.
It is a contract the compiler and runtime both understand.

### Compile-Time Budgets

<!-- corvid-context classify
prompt classify(text: String) -> String uses cheap_call:
    "Classify {text}"
-->

```corvid in classify
effect cheap_call:
    cost: $0.05

@budget($0.10)
agent bounded(text: String) -> String:
    first = classify(text)
    return classify(first)
```

Corvid can reject workflows whose declared worst-case cost exceeds the agent's
budget.

Why it is unique: most systems discover AI cost after execution. Corvid can
make cost a static bound.

### Confidence Gates

<!-- corvid-context search
tool search(query: String) -> String uses llm_decision
-->

```corvid in search
effect llm_decision:
    confidence: 0.95

@min_confidence(0.90)
agent bot(query: String) -> String:
    return search(query)
```

Confidence is a dimension that composes by weakest link. Agents can require a
confidence floor before autonomous action.

Why it is unique: confidence stops being a loose telemetry field and becomes a
constraint that can block unsafe autonomy.

## 2. AI-Native Ergonomics

### AI-Native Keywords

```corvid
model local:
    capability: basic

prompt say(name: String) -> String:
    requires: basic
    "Hello {name}"

agent hello(name: String) -> String:
    return say(name)
```

Corvid has syntax for agents, tools, prompts, effects, approvals, models, evals,
replay, and streams.

Why it is unique: the compiler can only protect what it can see. Corvid exposes
the AI boundaries directly in source.

### Trace-Aware Evals

```corvid-fragment
eval refund_accuracy:
    result = refund_bot(ticket)
    assert result.should_refund == true
```

Corvid eval declarations are designed to assert on behavior, including trace
events such as calls, approvals, ordering, and cost.

Why it is unique: output-only tests miss agents that get the right answer
through the wrong process. Trace-aware evals target process correctness.

In the build: `corvid test` runs a file's evals from its recorded
answers, with no key, scores each one, and fails when a score falls below
the committed baseline in `.corvid-evals/` ([evals in the build](./evals.md)).

### Replay And Receipts

```corvid
@deterministic
@replayable
agent classify(text: String) -> String:
    return text
```

Corvid executions can become traces, replay artifacts, diffs, signed receipts,
and verification bundles.

Why it is unique: AI behavior changes are usually invisible. Corvid turns them
into artifacts that can be audited and compared.

### Replay Quarantine For Durable Jobs

```corvid
@replayable
agent daily_brief(user_id: String) -> String:
    return "brief for " + user_id
```

```sh
# Original run records a typed JSONL trace at target/trace/jobs/<job_id>.jsonl
corvid jobs run --source app.cor --state queue.db --workers 1 --max-runtime-ms 0

# Replay reproduces the run from the trace. Every side-effect surface refuses
# to escape — recorded calls substitute, unrecorded ones fail closed with
# `QuarantineViolation` naming the surface (`llm`, `http`, `store`, `io`).
corvid jobs replay --source app.cor --job <job_id>
```

`@replayable` on an agent means more than "trace recorded." During replay,
Corvid's runtime quarantines four side-effect surfaces by construction: LLM
adapter calls, outbound HTTP, application store writes, and filesystem writes.
The durable job queue uses raw SQLite (not the application store) and the
trace writer uses a dedicated writer (not the application IO surface), so the
runtime can tell queue-internal persistence apart from application side
effects without any runtime-mode token.

Why it is unique: a "replay" in other ecosystems usually means re-running the
program and hoping nothing leaks. Corvid's replay refuses to leak by
construction. Differential replay is a separate, opt-in mode that intentionally
hits a live LLM for record-vs-live comparison; the default is the closed one.

### Governed Retrieval

- **Status**: shipped 2026-07-12; retired 2026-12-01 in favour of typed tables, which keep every guarantee below with the model in the type (see Embeddings That Know Their Model). Each call to the old tools warns (`W0210`) with its replacement.
- **Run it**: `corvid tour --topic governed-retrieval`
- **Tests**: `crates/corvid-driver/tests/executing_rag_through_driver.rs`
- **Spec**: `docs/reference/stdlib/rag.md`
- **What it is**: `rag_ingest` / `rag_search` — retrieval with the moat attached: index paths confined by the `[io] root` policy, failures as typed `Err` values, provenance keys on every retrieved chunk, trace/replay substitution (the embedder never fires on replay), and honest lexical degradation when no embedder is configured.
- **Non-scope**: loaders on the tool surface, reranking, effect-level `Grounded<T>` wrapping (waits for cross-module provenance composition, post-v1.0).

### Effect-Audited Skills

- **Status**: shipped
- **Run it**: `corvid add skill <dir|git:|github:> [--publisher-key k.hex]`, `corvid skill sign|update`
- **Tests**: `crates/corvid-driver/src/skills/` (mod: audit/verify/vendor + edited-skill catch + dishonest-label refusal; signing: sign/verify/tamper; source: github/git parsing + real file:// clone; pin: update cycle)
- **Spec**: `docs/guides/capabilities.md`
- **What it is**: the capability nutrition label — a skill's declared ceiling (capability groups, trust, cost, data) verified against a source-computed audit at add time AND on every check/run, so even edited skills cannot silently outgrow what the user consented to. DSSE-signed registry-free; hash-pinned sources; consent-gated updates.
- **Non-scope**: hosted registry (post-v1.0); reach (hosts/paths) is declared on the label, enforced at runtime by the existing policies.

### Typed MCP Add

- **Status**: shipped 2026-07-14
- **Run it**: `corvid add mcp <name> --cmd ...|--url ...`, `corvid mcp regen <name>`
- **Tests**: `crates/corvid-driver/src/mcp_codegen.rs` (typed/fallback/empty generation, generated-module-compiles, sanitization) + `McpRuntime::list_tools` over both transports
- **Spec**: `docs/guides/capabilities.md`
- **What it is**: discovery-first MCP onboarding — the server's schemas become one typed agent per tool (json-builder args), config lands untrusted-by-default, and the approval gate rides through the generated wrappers unchanged.
- **Non-scope**: schemas beyond the primitive v1 mapping fall back to `args_json: String`, stated in the generated comment.

### Prompt Injection Is a Compile Error

- **Status**: shipped 2026-07-15
- **Run it**: `corvid tour --topic injection-taint`
- **Tests**: `crates/corvid-types/src/tests.rs` (tainted-output-to-dangerous refusal, trusted() boundary, direct-source refusal, concatenation contagion) + the `taint.untrusted_cannot_reach_dangerous` guarantee row
- **Spec**: `docs/meta/50i-injection-taint-design.md`
- **What it is**: an effect's `data: untrusted` marks its results `Tainted<T>`; taint is contagious (concatenation, and prompt-output — an LLM that read untrusted text produces tainted output) and never assignable to `T`; passing it to an approval-requiring call is a compile error. `trusted(expr)` is the sole, greppable unwrap boundary. `Grounded<T>`'s provenance machinery inverted — tracking where untrusted data must NOT go. OWASP LLM #1, answered structurally.
- **Non-scope**: compile-time flow property (content-based jailbreak detection is the complementary `with judged` guard); whole-value granularity in v1; implicit sanitizer typing is v2.

### Replay-Safe Secret Access

- **Status**: shipped 2026-07-14
- **Run it**: `corvid tour --topic replay-safe-secrets`
- **Tests**: `crates/corvid-driver/tests/executing_secrets_cache_through_driver.rs` (value-to-program, trace-redaction, missing-is-modeled) + `crates/corvid-runtime/tests/replay_quarantine_corpus.rs::replay_rereads_secret_from_live_environment`
- **Spec**: `docs/reference/stdlib/secrets.md`
- **What it is**: `secret_read` with the trace problem solved instead of ignored — the program gets the real value, the recorded ToolResult carries a redacted copy (`secrets.trace_never_carries_value`, RuntimeChecked), and replay re-reads the live environment instead of substituting, so rotated credentials diverge honestly.
- **Non-scope**: `secret_read` returns a `String`, so a program that forwards it records it in that tool's events; the `Secret` type below closes that channel.

### Secrets That Never Reach a Trace, a Prompt or a Log

- **Status**: shipped on the interpreter (2026-11-24; tokens and passwords 2026-11-25); native code reads, holds and compares secrets, keys HMAC and password checks with them, and hashes passwords with the password recorded as `<redacted>` (2026-11-25)
- **Run it**: `corvid tour --topic secrets`
- **Tests**: `crates/corvid-types/src/tests/secrets.rs` (every refusal with its message: operators, methods, JSON, routes, stores, table columns, prompts, connectors, `ask`/`choose`, `main`; the recorded secret positions) + `crates/corvid-vm/src/tests/secrets.rs` (constant-time comparison, a tool receives the text while the trace holds `<redacted>`, an echoed secret is scrubbed in the trace only, `<secret>` display, JSON cannot mint a secret) + `crates/corvid-vm/src/tests/hmac.rs` (an HMAC keyed by a secret, a base64 key decoded from one that no tool can receive, neither traced) + `crates/corvid-driver/tests/secret_values.rs` (`secret("WEBHOOK_KEY")` through std/secrets, a trace file with `<redacted>` and no trace of the text, replay with a rotated key; an echoed secret's replay warns) + `crates/corvid-driver/tests/webhook_verification.rs` (a recorded Stripe and Standard Webhooks signature verifies with the signing key read by `secret(name)`, a tampered request is rejected, and the trace never holds the key) + `crates/corvid-vm/src/tests/passwords.rs` and `crates/corvid-driver/tests/tokens_and_passwords.rs` (an issued token reaches its tool as text and the trace as `<redacted>`, a password read by `secret(name)` hashes at the declared OWASP cost and verifies, neither appears in the trace file, replay substitutes the hash and draws a fresh token with a warning, and reports a divergence when the result depends on the token) + `crates/corvid-runtime/src/secret_arguments.rs` tests + `crates/corvid-abi/src/app_contract.rs::a_secret_never_appears_in_the_contract`
- **Spec**: `docs/reference/cryptography.md#secrets`
- **What it is**: a `Secret` type the program can compare (constant-time `==`), key an HMAC with and pass to tools but never reveal. The compiler refuses every way its text could leave the program, and every record of a tool call that takes one holds `<redacted>`, built from the declared parameter types at the one place trace payloads are built. Replay matches the redacted argument against the secret it re-reads from the environment. `random_token` issues a key that is a `Secret` from birth, and `hash_password` / `verify_password` store and check it as an Argon2id hash at a declared cost.
- **Non-scope**: in native code, passing a secret to a tool of the program's own; secret sources other than the environment and `random_token` (a request body cannot carry one); what a tool implementation does with the text it receives; showing a new key once in a route response and encrypted table columns, both on the [backend and AI roadmap](../backend-ai-roadmap.md).

### Provenance-Keyed Cache

- **Status**: shipped 2026-07-14
- **Run it**: `corvid tour --topic provenance-cache`
- **Tests**: `crates/corvid-driver/tests/executing_secrets_cache_through_driver.rs` (roundtrip, invalidation-key eviction, provenance eviction across namespaces, one-entry-per-address overwrite)
- **Spec**: `docs/reference/stdlib/cache.md`
- **What it is**: an in-run cache whose eviction composes with provenance — entries carry the provenance key of their source, and one `cache_invalidate_provenance` call drops everything derived from a changed source. Misses are modeled Ok states; all operations record/replay-substitute deterministically.
- **Non-scope**: in-memory per-run scope (durable caching is a different feature); String values in v1.

### MCP With Governance

| | |
|---|---|
| **Status** | Shipped |
| **Run it** | `corvid tour --topic mcp` |
| **Tests** | `crates/corvid-runtime/tests/mcp_integration.rs` — trusted round-trip, approval denial (no transport I/O), tool-side errors |
| **Spec** | `docs/reference/stdlib/mcp.md` |
| **Non-scope** | Client only (server is post-v1.0); no compile-time tool introspection; SSE transport streaming |

One governed surface — `mcp_call` — makes external MCP tools
subject to the full moat: untrusted-by-default approval gating,
trace + replay quarantine (replays never contact a server, never
prompt), budget-visible effect rows, and Err-value failures
including denial. A bare MCP client is commodity; MCP that cannot
bypass the governance is the invention.

### Governed Concurrency (`parallel:`)

| | |
|---|---|
| **Status** | Shipped |
| **Run it** | `corvid tour --topic parallel` |
| **Tests** | `crates/corvid-vm/src/tests/parallel.rs` — arm-ordered trace + identical replay |
| **Spec** | `docs/meta/46e-parallel-design.md` + effect-spec §10.6 (parallel composition operator) |
| **Non-scope** | Racing/select, cancellation, streaming arms, arbitrary arm bodies (post-v1.0) |

`parallel:` arms run concurrently while every moat guarantee
survives: costs SUM into `@budget`, trust maxes, confidence mins;
arm trace buffers flush in ARM ORDER at the join so a concurrent
run replays deterministically through the unchanged sequential
cursor; the error rule is arm-ordered. Concurrency that stays
governed is the invention — no mainstream runtime replays
concurrent LLM calls deterministically.

### Deterministic Time And Randomness

```corvid
import "std:time" use time_now_utc, time_format_iso
import "std:random" use random_int

agent schedule_followup(days: Int) -> String:
    now = time_now_utc()
    return time_format_iso(now.epoch_ms + days * 86400000)
```

Clock reads and random draws are tools, not builtins — so they are
traced, substituted under replay (a re-run reads the recorded
instant and draws the recorded value), and rejected inside
`@deterministic` bodies at compile time. Reproducibility comes
from the replay machinery the language already has, not from seed
management conventions.

Why it is unique: ordinary languages treat `now()` and `random()`
as ambient, untracked authority — the two most common reasons a
"deterministic" pipeline isn't. Corvid routes both through the
effect system.

- Shipped. Runnable: `corvid tour --topic deterministic-time`.
- Tests: `crates/corvid-driver/tests/executing_time_through_driver.rs`,
  `crates/corvid-runtime/tests/replay_quarantine_corpus.rs::replay_substitutes_recorded_time_and_random`.
- Spec: [`std.time`](./stdlib/time.md), [`std.random`](./stdlib/random.md).
- Non-scope: UTC only; no calendar arithmetic; no seeded PRNG surface.

## 3. Adaptive Routing

### Typed Model Routing

```corvid
model fast:
    capability: basic

model deep:
    capability: expert

prompt answer(q: String) -> String:
    route:
        q == "hard" -> deep
        _ -> fast
    "Answer {q}"
```

Models are declarations with capabilities and policy dimensions. Prompt routing
is checked against those facts.

Why it is unique: model selection becomes a typed program decision instead of a
string hidden in runtime glue.

### Progressive Refinement

<!-- corvid-context three-models
model cheap:
    capability: basic

model medium:
    capability: standard

model expensive:
    capability: expert
-->

```corvid in three-models
prompt classify(q: String) -> String:
    progressive:
        cheap below 0.80
        medium below 0.95
        expensive
    "Classify {q}"
```

Prompts can try cheaper models first and escalate only when confidence is not
high enough.

Why it is unique: cost-quality tradeoffs are visible in source and can be
reviewed with the rest of the program.

### Ensemble Voting

<!-- corvid-context claude-models
model opus:
    capability: expert

model sonnet:
    capability: standard

model haiku:
    capability: basic
-->

```corvid in claude-models
prompt classify(q: String) -> String:
    ensemble [opus, sonnet, haiku] vote majority
    "Classify {q}"
```

One prompt can dispatch to multiple models and fold the responses through a
typed voting strategy.

Why it is unique: consensus becomes a language-level strategy, not an
unreviewed helper function.

### Jurisdiction And Privacy Routing

```corvid
model eu_private:
    jurisdiction: eu_hosted
    compliance: gdpr
    privacy_tier: strict
    capability: expert
```

Model declarations can include privacy, compliance, and jurisdiction facts.

Why it is unique: data-placement policy can be checked before a prompt crosses
the wrong boundary.

## 4. Streaming

### Streaming Effects

```corvid
agent count() -> Stream<Int>:
    yield 1
    yield 2
```

Streams are typed values that can carry provenance, confidence, cost, and
backpressure semantics.

Why it is unique: streaming AI is usually an untyped callback path. Corvid keeps
it inside the language.

### Progressive Structured Streams

```corvid
type Plan:
    title: String
    body: String

agent read(snapshot: Partial<Plan>) -> Option<String>:
    return snapshot.title
```

`Partial<T>` exposes complete fields as they arrive while the rest of a
structured response is still forming.

Why it is unique: users can work with partial structured output safely instead
of parsing incomplete JSON.

### Typed Stream Resumption

<!-- corvid-context draft
prompt draft(topic: String) -> Stream<String>:
    "Write about {topic}"
-->

```corvid in draft
agent capture(topic: String) -> ResumeToken<String>:
    stream = draft(topic)
    return resume_token(stream)
```

`ResumeToken<T>` preserves the stream element contract across interruption and
continuation.

Why it is unique: resumption is typed. A token for one stream shape cannot be
used as another.

### Declarative Fan-Out / Fan-In

<!-- corvid-context events
type Event:
    kind: String

agent source() -> Stream<Event>:
    yield Event("created")
-->

```corvid in events
agent fanout() -> Stream<Event>:
    groups = source().split_by("kind")
    return merge(groups).ordered_by("fair_round_robin")
```

Streams can split by structured fields and merge back with deterministic
ordering.

Why it is unique: stream topology is declared in the program, so the compiler
and runtime can preserve ordering and effect metadata.

## 5. Verification

### Proof-Carrying Dimension Registry

```corvid
effect local_policy:
    data: pii
    reversible: true

tool read_profile(id: String) -> String uses local_policy
```

Custom effect dimensions can be distributed as signed artifacts with law checks,
proof pointers, and regression programs.

Why it is unique: the effect system can grow without asking users to trust
arbitrary executable packages.

### Adversarial Bypass Testing

<!-- corvid-context transfer
effect transfer_money:
    trust: human_required
-->

```corvid in transfer
tool refund(id: String) -> String dangerous uses transfer_money

@trust(human_required)
agent safe_refund(id: String) -> String:
    approve Refund(id)
    return refund(id)
```

Corvid includes a bypass taxonomy so the effect checker can be attacked by a
deterministic adversarial corpus.

Why it is unique: the language uses adversarial testing against its own safety
claims instead of treating them as prose.

## 6. The Application Surface

### Define Once, Get Everything {#the-application-surface}

A Corvid backend describes its whole public interface as a machine-readable
**Application Contract**. From that one artifact the compiler emits a standard
OpenAPI 3.1 document, an AI-native `corvid-ai.json`, a universal console, and
typed client SDKs — no hand-written glue.

<!-- corvid-context echo
agent echo_stream(message: String) -> Stream<String>:
    yield message
-->

```corvid in echo
public type Answer:
    text: String
    score: Int where between(0, 100)

public agent classify(question: String) -> Answer:
    return Answer(question, 90)

public agent chat(message: String) -> Stream<String>:
    return echo_stream(message)
```

```bash
corvid contract app        # the machine-readable Application Contract
corvid contract openapi    # standard OpenAPI 3.1 (any client generator consumes it)
corvid contract ai         # the AI-native event/grounding/cost metadata
corvid contract ts-client  # a typed TypeScript client
corvid generate sdk --language swift|kotlin|python
corvid generate frontend --framework react   # a runnable starter project
corvid dev                 # a universal, contract-driven console
```

Why it is unique: OpenAPI describes ordinary HTTP; it cannot express streaming
event protocols, approvals, grounding, confidence routing, or per-cost budgets.
Corvid's contract does, and every generated client, the console, and the SDKs in
four languages read the SAME contract — so no two platforms can disagree about a
type's shape.

The Swift, Kotlin and Python models encode and decode the public JSON mapping
themselves: a sum type travels as `{"tag": "variant", "type", "variant",
"fields": [...]}`, a `Result` as `{"tag": "ok", "ok"}` or `{"tag": "err",
"err"}`, a map whose keys are not `String` as `[key, value]` pairs, and an
absent value as `null`. Each SDK describes `JsonError` and the `Page` envelope
from the compiler's own field lists. Kotlin needs only the
`kotlinx-serialization-json` runtime, and Swift uses Foundation's
`JSONEncoder` and `JSONDecoder`.

### Typed Errors That Reach The Frontend

A route or an action declared `-> Result<T, E>` that returns `Err` is answered
`422`, or `409` when `E` is a conflict, by `corvid serve` and a built server
alike. The contract and OpenAPI list that status with the `Err` case as its
body, and the TypeScript and Python clients read that answer as the typed `Err`,
a discriminated union a frontend handles case by case: the compiler-enforced
exhaustiveness of a Corvid `match` extended across the HTTP boundary. One
function decides the status for both servers, the contract and every client
([A route or an action that returns an error](../book/12-errors.md#a-route-or-an-action-that-returns-an-error)).

A case of an error type can carry `@status(code)`, and both servers answer a
returned error of that case with it. The contract, OpenAPI and both generated
clients list each status, and the client tells the cases apart by the body.
`@ui(...)` presentation defaults are kept in the contract and the TypeScript
client's `Meta` table for a page to read.

### Identity, Safe By Construction

`identity` declares the sign-in providers and session posture. Every OAuth
safe-default (Authorization Code + PKCE, JWKS verification, secure http-only
cookies, session rotation, CSRF, refresh rotation, encrypted tokens, redacted
logs) is the default AND mandatory: making a session insecure is a **compile
error** unless a loud `insecure_opt_out: true` is present. Account linking runs
an explicit-confirmation flow with no silent email-match merge, and a per-user
connector token is a distinct credential the runtime refuses to accept as a
login session. A local mock IdP plus source-bypass mutators + JWT byte-fuzz
prove the safe-defaults cannot be bypassed.

Why it is unique: identity is usually a library you can misconfigure. In Corvid
the insecure configuration is the one you have to fight the compiler for.

## 7. The Complete Application Runtime

### The Backend Proves Its Own Contract, Or Refuses To Start {#the-complete-application-runtime}

The application surface makes a Corvid backend describe its whole public
interface. The complete application runtime makes the runtime **prove it
implements that interface** — the two must never disagree. Every declared route shape executes through the interpreter tier: a
path parameter (`path.id`), a typed query struct (`query.status`), and a typed
JSON body (`body.item`) each run their handler body through the ordinary agent
machinery, so effects, approval, provenance, and replay apply to route execution
automatically.

The runtime executes the HTTP-boundary types the contract advertises. A
`Stream<T>` route streams end-to-end as Server-Sent Events: a `chunk` event per
item (a `Result` item's `Err` is a value inside `chunk`), then `completed` with
`null`, or `failed` with a public `{error, detail}` that never holds the error's
own text. The generated TypeScript client calls the route by its declared method
and path (`api.route("GET /boards/{board}/feed", 7)`) and reports a connection
lost before either terminal event as `interrupted`. An `Upload<Format>` body is parsed from the multipart
request — accepted-MIME and max-size enforced at the boundary — and read through
`body.text()` / `body.bytes()` / `body.filename()`. A `Page<Item>` response is
built with `Page(items, next_cursor)` and serialized as the standard
`{items, next_cursor, has_more}` cursor envelope, `has_more` derived. Each falls
straight out of the language's own type with zero glue.

An upload route has no hidden interpreter-wide size default. The source must put
`@upload(max_mb: N)` or `@upload(max_bytes: N)` immediately before a direct
`body Upload<Format>` route; omission is a compile error. The compiler emits
that exact maximum and the resolved MIME set into the Application Contract and
OpenAPI, and `corvid serve` enforces the same values at the multipart boundary.
The contract, generated clients, and running backend therefore cannot disagree
about the accepted file.

**Contract Closure** guarantees the surface and the runtime can never drift.
Before `corvid serve` / `corvid dev` bind a listener, they walk the public HTTP
surface the Application Contract advertises and assert a runtime execution path
exists for every route. A route the contract describes but the runtime cannot
yet serve is a **startup error**, never a silent runtime `501`:

```corvid
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")

traces: none

server secure_api:
    timeout: 30s
    route GET "/secret" -> json String requires authenticated:
        return "classified"
```

```bash
corvid check main.cor   # ok — the source compiles cleanly
corvid serve main.cor   # STARTS — `requires authenticated` is contract-closed
curl -i .../secret      # 401: `corvid serve` resolves the caller's session to a
                        #   verified `actor` and enforces the policy BEFORE the
                        #   handler runs; the classified body never leaks.
```

The closure surface is driven by a capability snapshot in which each capability
was turned on as it was built (route execution ✓, streaming ✓, uploads ✓,
pagination ✓, authorization enforcement ✓) — the interpreter tier is now
complete, so the running backend can never advertise more than it delivers. The
refuse-to-start mechanism still guards any future capability and the native tier;
until a capability lands, an advertising route is a startup error (`E5204`),
never a silent runtime `501`.

Why it is unique: every other framework lets a server route return `501` — or
worse, a plausible-but-wrong response — for an endpoint its API docs promise. In
Corvid the developer's own source is the forcing function: writing a route the
runtime can't serve refuses the whole process, loudly, at startup.

### Cancel Fast, But Never Past a Point of No Return {#parallel-cancellation}

A `parallel:` block runs its arms concurrently and fails fast — when one arm
errors, the others are asked to stop. Corvid adds the guarantee that makes
concurrent effects safe: **a branch past a non-reversible effect boundary is
never cancelled.** The moment an arm dispatches an irreversible tool — a write,
a `POST`, any effect whose composed row is `reversible: false` — it is shielded
and runs to completion, even if a sibling has already failed. Only arms that
have done nothing irreversible are cancelled, and they stop at a tool-dispatch
boundary *before* their next effect, so a cancelled arm never leaves a
half-finished irreversible action behind.

<!-- corvid-context arms
agent read_arm() -> Bool:
    return true

agent commit_arm() -> Bool:
    return true
-->

```corvid in arms
agent worker() -> Bool:
    parallel:
        a = read_arm()      # reversible — cancelled cleanly if a sibling fails
        b = commit_arm()    # once it commits its write it is SHIELDED, always completes
    return b
```

Cancellation is **cooperative, not preemptive** — each arm checks a shared flag
at each tool-dispatch boundary — precisely so it can hold that line without a
race (a preemptive abort could stop an arm *inside* an irreversible call, after
the effect fired). And because live cancellation is timing-dependent, every
block records each arm's outcome, reversibility, and dispatch boundary, and
Substitute-mode replay **reproduces the exact run deterministically**: a
cancelled arm replays to its recorded boundary and stops, a shielded arm reaches
its recorded terminal, and non-cancelling blocks replay byte-identically. The
replay/trace determinism moat holds through cancellation.

Why it is unique: concurrent frameworks cancel tasks with no notion of what
those tasks have irreversibly done — and none can deterministically replay a
cancelled concurrent run. Corvid's effect system knows exactly which branch has
crossed a point of no return, and its trace pins the one true run.

### First Login Is An Explicit Compile-Time Decision {#first-login-is-an-explicit-compile-time-decision}

Declaring an `identity` block makes `corvid serve` mount the entire login
surface — `/auth/{provider}/login`, `/callback`, `/logout`, `/session` — wired to
Authorization Code + PKCE, a single-use signed state, an OIDC nonce, and JWKS
signature verification, with a Secure/HttpOnly/SameSite session cookie. The
invention is what the compiler forces you to decide *first*: **how an unknown,
verified user becomes an account.** There is no silent default. An identity block
that declares OAuth providers but does not state its first-login policy is a
compile error:

```text
E5210 First-login policy required: identity `users` declares OAuth providers but
does not state how an unknown verified subject is provisioned.
Add: provisioning: first_login: open | invited
```

```corvid
identity users:
    provider google
    provider github
    provisioning:
        first_login: invited          # or: open
        tenant: from_invitation        # or: fixed("public") / from_claim("org") allow "acme"
```

Because the choice sets an app's whole registration and tenancy posture, silence
must not pick it — defaulting to auto-provision would let an enterprise app
become open-registration the instant anyone with a matching account hit the
callback. So the posture is declared in source (the "no hidden defaults for
consequential policy" rule), `open` and `invited` are executable today, and
`approval_required` parses but will not compile until the runtime can execute it
completely — a policy is never silently downgraded to a weaker one.

The identity a login resolves to is **always established server-side, keyed on the
provider's own authoritative id** — `(issuer, subject)` from a verified ID token
for OIDC providers, or `(provider, user_id)` from a server-to-server userinfo
fetch for OAuth2-only providers (github/slack/discord). It is never an email and
never a claim the caller controls: Corvid does not identify or merge accounts by
email, and a tenant comes only from fixed config, a verified invitation, or an
allowlisted issuer claim. The callback runs a strict order — validate the
single-use state (PKCE + nonce), exchange the code, verify the token or fetch
userinfo, recognise the subject or provision under the declared policy, and issue
the session only after provisioning succeeds.

Why it is unique: everywhere else, first-login provisioning is a runtime setting
you can leave on its permissive default. In Corvid it is a decision the program
must state to compile at all.

### Complete Approval Policies Are Source, Not Middleware {#complete-approval-policies}

<!-- corvid-context payments
type Payment:
    amount: Int

type Receipt:
    id: String

agent submit_payment(payment: Payment) -> Receipt:
    approve SubmitPayment(payment.amount)
    return Receipt("r1")

identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("main")
    roles:
        finance_reviewer: "approvals.decide"
-->

```corvid in payments
traces: none

server payments:
    timeout: 30s
    @approval(role: "finance_reviewer", risk: "financial_transfer", data: "financial", expires_ms: 600000, max_cost_usd: $2500.0, irreversible: true)
    route POST "/payments" body Payment -> json Receipt requires authenticated:
        return submit_payment(body)
```

When a served route can reach `approve`, Corvid requires the whole operational
decision contract in source: reviewer role, risk, data class, expiry, cost
ceiling, and reversibility. All six values lower through the Application
Contract into the durable queue record. The server cannot substitute defaults.
The compiler also proves that the reviewer role exists and that the identity
model grants `approvals.decide`; a policy on a route with no reachable approval
is rejected as dead configuration.

At the decision boundary the runtime resolves roles fresh and requires the
reviewer to hold both the exact source-declared role and the permission, in the
same tenant, with valid CSRF, while enforcing separation of duties. An actor
with `approvals.decide` through an unrelated role cannot be treated as the
required reviewer.

Why it is unique: frameworks usually split the approval call, reviewer
middleware, queue schema, TTL, audit record, and UI metadata across unrelated
files. Corvid compiles one policy into every layer and refuses any incomplete
path.

### Protocol-Typed Connectors {#protocol-typed-connectors}

<!-- corvid-context github
type Repo:
    name: String

choice GithubError:
    NotFound
    Other(reason: String)

effect http_read:
    data: external
-->

```corvid in github
connector github:
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    timeout: 10s
    redirects: never
    published: no
    retry: 3
    rate_limit: 60 per 60s
    circuit_breaker: 5
    modes: [mock, replay, real]
    operation get_repo(owner: String, repo: String) -> Result<Repo, GithubError> uses http_read:
        GET "/repos/{owner}/{repo}"
        on status 404 -> NotFound
        mock: Ok(Repo("corvid"))
```

An external API is declared in source as a `connector`, and each `operation` is a
callable tool with a declarative HTTP body. Four things the language forces or
composes make this different from a client library:

1. **A credential is a `secret(...)` reference, never a literal** — a bare-string
   credential is a parse error. It resolves at dispatch into a request header and
   never enters the IR, a trace, or an error message.
2. **The execution mode is chosen at the boundary, with no default.** A connector
   declares the `modes` it may run in; the deployment selects one with
   `corvid run --mode`. Omitting `modes` is a compile error, and selecting a mode
   the connector doesn't allow (or one the runtime can't execute) refuses at
   startup — a program can never reach a real provider by silence.
   The same holds for how long a request may take and where it may be
   redirected: `timeout: <n>s` and `redirects: never | same_host |
   allowed_hosts` are required, a redirect never carries the credential to
   another origin, and in `real` mode a connector whose host is not in
   `[http] allow` refuses at startup.
3. **The same unchanged file runs three ways.** `mock` evaluates the compiled
   `mock:` payload; `real` makes the HTTP request; `replay` serves a recorded
   interaction and never falls through to a real call (the credential is absent
   from the recording by construction).
4. **An operation IS a tool, so the moat composes.** A `dangerous` operation still
   needs a prior `approve`; budgets, taint, and provenance still apply; and
   `on status <code> -> Variant` turns an HTTP status into a typed `Result` error
   the compiler makes you handle.

Why it is unique: other ecosystems express base URLs, auth, retries, mocks, and
recorded fixtures as scattered runtime glue and test config. Corvid makes the
integration — and the decision of whether it touches the real world — part of the
program's static contract.

### Verified Provider Protocols {#verified-provider-protocols}

Some provider calls do not finish when the response arrives. You submit, and the
real work happens minutes or hours later. Everywhere else that means a hand-rolled
poll loop, and the poll loop is where the bugs live: the timeout nobody tuned, the
retry that submits a second job, the restart that loses the work, the response
field read before anyone checked it was there.

An `async:` block declares the temporal contract as part of the operation:

```corvid-fragment
operation submit_shipment(order: String) -> Job dangerous uses http_write:
    POST "/shipments" body order
    async:
        statuses: [queued, processing, completed, failed]
        initial: queued
        terminal: [completed, failed]
        deadline: 600s
        deadline_target: failed
        idempotency: intent
        poll GET "/shipments/{id}"
        every: 30s
        cancel POST "/shipments/{id}/cancel"
        on_protocol_change: refuse
        state queued:
            on queued -> queued
            on processing -> processing
            on completed -> completed
            on failed -> failed
```

**What the compiler proves.** Every status declared exactly once; transition
tables total over the status universe; every state reaching a terminal; non-zero
deadline and cadence; a non-mutating poll; and a mutating submit passing the
`dangerous` approval boundary. The worst-case observation count
(`deadline / interval`) multiplies the operation's cost, so a protocol cannot
poll its way past a `@budget` — polling is a compile-time bound, not a runtime
surprise.

**What the runtime guarantees.** The intent is checkpointed *before* the submit
request leaves the process, so a crash between "intent recorded" and "submit
acknowledged" cannot lose the work. The provider job id is bound only from the
JSON-decoded response — never guessed, never assumed from the request. Every
observed transition is checkpointed, so a restart resumes at the last observation
instead of re-submitting. The call returns only on a declared terminal state: the
submit response is never mistaken for completion.

**Exactly-once needs the provider, so the source declares how to ask.**

Durability alone cannot make a submit exactly-once. It stops Corvid re-sending
work it *knows* it sent, but there is one window it cannot see into: the provider
accepted the request and the process died before the acknowledgement was
checkpointed. Corvid believes nothing was sent. Only the provider can break that
tie, and only if it was given something to recognise.

```corvid-fragment
idempotency: intent via header "Idempotency-Key"
```

Omitting the transport is a compile error. Corvid cannot guess which header a
given provider honours, and guessing wrong fails *silently* — the duplicate is
created and nothing complains. Only the header form ships: attaching a header is
something the request builder can always do, whereas injecting a body field would
require the operation's body to be a JSON object, which its declared encoding does
not guarantee.

The key travels on the **submit only**. A poll is a read; sending an idempotency
key on it would invite a provider to treat observations as retried writes.

**What identifies an invocation.** Arguments are not an identity. "Ship order-1"
written twice, or written once in a loop that runs twice, is two pieces of work.
The intent key is derived from the connector, operation, arguments, the
**callsite**, and **which execution of that callsite** this is — so distinct calls
stay distinct, and a resumed run (which replays the agent from the start)
reproduces both and re-finds its own intents.

**What is still narrower than it reads.** "Typed response" means JSON-decoded, not
schema-validated: binding happens on raw JSON and type decoding occurs after the
lifecycle returns, so a malformed submit response can create a provider job and
fail later. Checking the response before binding it is planned.

**What happens when things go wrong.** A provider's `Retry-After` can slow the
declared cadence but never speed it past what the source declared. Transient poll
failures are tolerated — the submitted job is still out there — while
`circuit_breaker: N` consecutive failures give up on *observing* without giving up
on the intent. Cancelling is honest about what it can do: exact before submit,
compensated through the declared `cancel` endpoint after it, and explicitly
DETACHED when no endpoint is declared, saying plainly that the provider job is
still running.

**What happens when you edit it.** Changing a protocol with intents in flight is a
consequential decision, so `on_protocol_change: refuse | resume` is required and
omitting it is a compile error. You never bump a version number: Corvid
fingerprints the canonical protocol graph, so re-ordering, reformatting, or
changing the policy itself are not drift, and a real edit is. When a change is
detected the diagnostic says *what* changed (`deadline=600 -> 900`,
`state complete: removed`), not merely that something did.

**What you can learn before deploying.** `corvid connectors simulate` explores what
a provider could do to you — the shortest behaviour reaching each terminal, the
behaviours that never terminate on their own, and the worst-case observation count
the budget is charged for. It drives the same transition engine the runtime uses,
so what it predicts is what runs.

Why it is unique: other ecosystems give you a job queue, or a retry library, or a
state-machine DSL, and leave the correspondence between them to code review.
Corvid makes the provider's *timeline* a checked part of the program — durable
submission, budget-bounded polling, honest cancellation, and replayable history
falling out of one declaration.

## Proof Matrix

| Invention | Status | Runnable command | Test coverage | Spec | Explicit non-scope |
|---|---|---|---|---|---|
| Approve Before Dangerous | Shipped | `corvid tour --topic approve-gates` | `crates/corvid-types/src/lib.rs` | [`03-typing-rules.md`](./effects-spec/03-typing-rules.md) | Proves the approval boundary, not approval quality. |
| Dimensional Effects | Shipped | `corvid tour --topic dimensional-effects` | `crates/corvid-types/src/effects.rs` | [`02-composition-algebra.md`](./effects-spec/02-composition-algebra.md) | Proves declared contracts, not provider honesty. |
| Grounded<T> | Shipped | `corvid tour --topic grounded-values` | `crates/corvid-types/src/effects/grounded.rs` | [`05-grounding.md`](./effects-spec/05-grounding.md) | Proves source linkage, not source truth. |
| Strict Citations | Shipped | `corvid tour --topic strict-citations` | `crates/corvid-vm/src/tests/dispatch.rs` | [`05-grounding.md`](./effects-spec/05-grounding.md) | Checks citation evidence, not factual correctness. |
| Provenance Propagation + `@grounded_pure` | Shipped | `corvid tour --topic provenance-propagation` | `crates/corvid-types/src/tests.rs` (`grounded_pure_*`, `grounded_coercion_*`) + `tests/corpus/combined_all.cor` + `tests/corpus/legacy_grounded_coercion.cor` | [`grounded-propagation-design.md`](../meta/grounded-propagation-design.md) | `@grounded_pure` forbids laundering inside a body; trust in the upstream retrieval source is the operator's responsibility. |
| Compile-Time Budgets | Shipped | `corvid tour --topic cost-budgets` | `crates/corvid-types/src/effects/cost.rs` | [`07-cost-budgets.md`](./effects-spec/07-cost-budgets.md) | Static declared costs, not invoice reconciliation. |
| Confidence Gates | Shipped | `corvid tour --topic confidence-gates` | `crates/corvid-types/src/tests.rs` | [`06-confidence-gates.md`](./effects-spec/06-confidence-gates.md) | Depends on calibrated adapter confidence. |
| AI-Native Keywords | Shipped | `corvid tour --topic language-keywords` | `crates/corvid-syntax/src/parser/tests.rs` | [`01-dimensional-syntax.md`](./effects-spec/01-dimensional-syntax.md) | Does not replace ordinary general-purpose code. |
| Trace-Aware Evals | Shipped | `corvid tour --topic eval-traces`; `corvid test <file>` runs its evals from recorded answers, `--update-baseline` records the scores | `crates/corvid-types/src/lib.rs` + `crates/corvid-cli/tests/test_eval_baseline.rs` (scores, baseline, regressions, removed and new evals, an unreadable baseline) + `crates/corvid-cli/tests/test_recorded_answers.rs` | [`12-verification.md`](./effects-spec/12-verification.md), [`evals.md`](./evals.md) | Evals run on the interpreter, not natively; live runs are reported, not compared with the baseline. |
| Local Models With Checked Tensors | Shipped | `corvid tour --topic local-models`; `import model "<file>.onnx" as m`, `import model "tokenizer.json" as tok` or `import model "<file>.gguf" as local_chat` with `route: _ -> local_chat`, in a program built with `--features local-models` | `crates/corvid-driver/tests/model_imports.rs` (a call runs with exact results, a wrong shape is E0242, a changed pinned file E0340, a missing file E0339, `@budget` charges the call, an unknown element E0241, the refusal without the feature) + `crates/corvid-runtime/tests/model_calls.rs` (traced identity and latency, replay without building the model, changed input and file diverge, Int64 beyond 2^53) + `crates/corvid-driver/tests/tokenizer_imports.rs` (encode, count and decode run; `decode` takes one sequence, E0242; three operations only, E0243; `@budget` charges each) + `crates/corvid-runtime/tests/tokenizer_calls.rs` (traced by operation with the file's identity; replay serves the answer; a changed input or file diverges) + `crates/corvid-driver/tests/language_model_imports.rs` (a routed prompt is answered by the local model, traced under its name and replayed without its weights; a typed answer is a value of its type, traced and replayed; a typed stream answers as a hosted one does; a prompt whose own words and shape fill the context is E0244; calling it is E0243; `@budget` charges it; a module routes its prompts to its own model, checked against it, and two files may each import a language model under one name, each file's prompts answered by its own) + `crates/corvid-models/tests/gguf_files.rs`, `gguf_generation.rs` and `gguf_reference.rs` (the tokenizer matches real Qwen2.5 and Llama 3.2 `tokenizer.json`) + `crates/corvid-models/tests/onnx_models.rs` + `crates/corvid-driver/tests/model_outputs.rs` (several outputs as `model.Outputs`, traced once and replayed; a missing field E0202; another model's outputs another type; an output name that is not a Corvid name E0243) + `crates/corvid-driver/tests/tensor_json.rs` (a tensor's JSON form round-trips, held to its declared type) | [`local-models.md`](./local-models.md) | Native and WebAssembly calls, and model outputs whose names are not Corvid names are refused by name for now; SentencePiece GGUF tokenizers match the model's own `tokenizer.json` (Llama 2, verified); GGUF runs on the CPU; no model is bundled or downloaded. |
| Malformed Output Cannot Happen | Shipped | `corvid tour --topic constrained-generation`; a typed prompt with `route: _ -> local_chat` to an imported `.gguf` model, in a program built with `--features local-models` | `crates/corvid-driver/tests/language_model_imports.rs` (a typed answer is a value of its type, equal to what the same file generates under the constraint, traced and replayed without the weights; a shape that fills the context and a typed stream are E0244) + `crates/corvid-driver/tests/output_constraints.rs` (the reply schema of every kind of Corvid type compiles, the public JSON is accepted and near misses refused) + `crates/corvid-models/tests/gguf_constrained.rs` (random-weight models answer only valid values over many seeds; an answer that cannot finish is refused) + `crates/corvid-models/src/constraint.rs` unit tests (`Int` held to every value of its 64 bits, `oneOf` only when exclusive, formats by name) | [`local-models.md`](./local-models.md#answering-prompts-with-a-local-language-model), [`constrained-generation.md`](../proposals/constrained-generation.md) | Local models only. Typed streams, refinement ranges and lengths are not constrained; refinements are checked when decoded. |
| Embeddings That Know Their Model | Shipped | `corvid tour --topic embeddings` | `crates/corvid-driver/tests/embedding_types.rs` (another model's embedding is another type) + `embedding_calls.rs` (`embed` traced, replayed and charged; a vector of the wrong length fails by name) + `tables_embedding_columns.rs` (stored with its model and read back exactly; another model's vector refused by name) + `tables_nearest.rs` (ranked by closeness on SQLite and PostgreSQL, a replay ranks alike, ties keep key order, a search with another model refused without reading a row, `searched approximately` builds an HNSW index) + `ranked_type.rs` (one `{item, score}` in every client, no program constructs a score) + `text_chunks.rs` + `local_embeddings.rs` (a sentence-transformers folder embeds, stores, searches with `nearest`, reranks and replays with no provider, on SQLite and PostgreSQL; the identity is the folder's; a text too long is refused by name) + `tables_grounded.rs` (a `grounded` table's results name their row as the source, are sent as `{value, sources}`, and can be cited; an answer quoting none is refused; `E0258`) | [`tables.md`](./tables.md#search-by-meaning), [design](../proposals/embedding-types.md) | The interpreter only: native builds refuse embedding tables and `Ranked` by name (`TextChunk` runs natively); a live view of a search is refused until its design is reviewed; no model is bundled or downloaded. |
| Fan Out Within a Written Limit | Shipped | `corvid tour --topic dynamic-fan-out` | `crates/corvid-vm/src/tests/fan_out.rs` (results in input order when items finish in reverse; never more than the limit at once; the first failure fails it and no item starts after; a named limit outside 1 to 256 refused; a budgeted fan-out checked against its most items, and refused over a list of unknown length; a recorded fan-out replays without calling the tool; a traced fan-out is one lineage group with a branch per item in input order, the finished, the failed and the never-started) + `crates/corvid-runtime/src/lineage_trace.rs` (each item's steps under its branch; an older trace takes its branches from the outcomes) + `crates/corvid-driver/tests/fan_out.rs` (the value's type; the limit required and from 1 to 256, E0246; a non-`List`, E0247; a one-expression body; refused inside `atomic:`; a native build takes it) + `crates/corvid-codegen-cl/tests/parity/fan_out.rs` (both tiers agree, under the leak detector: order, a failing item, a `try` that catches, the limit's reason, runs waiting at once up to the limit) + `crates/corvid-codegen-cl/tests/replay_native.rs` (a compiled fan-out records and replays) | [`dynamic-fan-out.md`](../proposals/dynamic-fan-out.md) | The interpreter and native binaries; WebAssembly refuses it by name. The body is one expression. Non-scope: streaming results as they finish. |
| Overnight AI Work, Paid For Once | Shipped | `corvid tour --topic batch-requests`; `corvid jobs enqueue <agent>` with an OpenAI or Anthropic key, or an action served by `corvid serve` with `runs kept:`, `runs at once:` and `CORVID_SERVE_DATA_DIR` | `crates/corvid-driver/tests/job_journal.rs` (a job that runs again repeats no call it made; a waiting job releases its worker, uses no attempt and runs again at its time) + `a_retried_job_repeats_no_paid_call.rs` (a job that fails after an embedding, speech, an image, a transcript, a reranking, a local model's run or a streamed connector call and runs again makes none of them again; a journal written before these were recorded still resumes) + `batch_prompts.rs` (waits twice through the real job executor, submits once, the visit before it not repeated, charged the batch price; a lost batch id found by custom id; refused outside a job and for a provider with no batch API; `E0260`; batch prices as a pair) + `openai_batch.rs` (JSONL upload, metadata, found on any page, a failed request's reason) + `anthropic_batch.rs` (submitted once with the provider's id, an unknown submission refused never resubmitted, a certain refusal resubmitted) + `contract_cost.rs` (the bound at batch prices) + `crates/corvid-cli/tests/serve_durable_runs.rs` (frontend's acceptance through a real `corvid serve` with a restart: one POST, waiting, `0 of 1`, the typed result with a fixed expiry, IDs increasing across the restart; revoked access stops the run; startup refusals; `409 respond_async_required`; `runs at once: 2` runs two beside each other and queues the third) | [`11-prompts.md`](../book/11-prompts.md#batch-requests), [`batch-requests.md`](../proposals/batch-requests.md), [`durable-action-runs.md`](../proposals/durable-action-runs.md) | Interpreter only: native and WebAssembly refuse a batch prompt by name. Not yet: batch prompts that call functions, grouping calls into one batch, Gemini, a count per action rather than one for the program. |
| Every Kind of Model, One Declaration | Shipped | `corvid tour --topic every-kind-of-model`, with OpenAI and Anthropic keys | `crates/corvid-driver/tests/speech_synthesis.rs` (audio held to `speaks:` and `voice:`, a wrong format refused, traced by hash and replayed) + `image_generation.rs` (an image held to `draws:`, `size:` and `quality:`, another format refused, a native build drawing and replaying) + `provider_cache.rs` (the fixed text marked for Anthropic's cache, nothing marked without the declaration, `E0248`, `E0254`) + `hosted_transcription.rs` (the same `Stream<Segment>` as local Whisper) + `reranker_imports.rs` (results ranked by a local cross-encoder, sources kept) | [`local-models.md`](./local-models.md), [`ai-breadth.md`](../proposals/ai-breadth.md) | Hosted rerankers wait on accounts the owner chooses; hosted transcription answers one OpenAI response whole; native builds speak and draw but refuse hosted transcription and reranking by name, and WebAssembly builds refuse all of them. |
| Typed Items As The Model Writes Them | Shipped | `corvid tour --topic typed-item-streams`; a `Stream<T>` prompt on OpenAI, Anthropic, Gemini, Ollama or a local model | `crates/corvid-vm/src/tests/stream.rs` (every item in order, zero items, items delivered before a dropped connection, a malformed item named, a `with repair` stream answered whole) + `crates/corvid-driver/tests/hosted_typed_streams.rs` (each provider's own stream format, split inside items) + `language_model_imports.rs` (a local model's streamed items equal its whole constrained answer, replayed without weights) + `crates/corvid-runtime/src/llm/stream_items.rs` and `item_relay.rs` (every split point, OpenAI's strict form turned back) | [`11-prompts.md`](../book/11-prompts.md#a-stream-of-typed-items), [`typed-prompt-streams.md`](../proposals/typed-prompt-streams.md) | Interpreter only. A prompt that must be judged whole yields its items when the answer ends; `Stream<List<T>>` yields whole lists. |
| Transcripts That Cannot Give Orders | Shipped (local and hosted models) | `corvid tour --topic speech-to-text`; `import model "<whisper folder>" as listen`, then `listen.transcribe(audio)`, in a program built with `--features local-models` | `crates/corvid-driver/tests/speech_model_imports.rs` (the streamed segments equal the model's own transcript; traced by the audio's SHA-256 and length, never the audio; replayed without the weights, also when the loop calls a model per segment; other audio diverges; a `String` argument is E0242, other uses E0243; the text needs `trusted`; the contract lists `Segment` and its JSON carries ISO durations) + `crates/corvid-models/tests/whisper_transcription.rs`, `whisper_audio.rs`, `whisper_folders.rs` and the ignored real-model checks + `crates/corvid-driver/tests/hosted_transcription.rs` (a declared `transcribes: true` model gives the same `Stream<Segment>`, traced by the audio's hash, replayed without the provider; an answer without segment times and non-audio are refused by name; methods follow declarations; `@budget` charges the call) | [`local-models.md`](./local-models.md#transcribing-speech) | Translation, word-level timestamps and live microphone input are later; greedy decoding without the temperature fallback; hosted transcription is OpenAI only and arrives whole; interpreter only. |
| Replay And Receipts | Shipped | `corvid tour --topic replay-receipts` | `crates/corvid-cli/tests/bundle_verify.rs` | [`14-replay.md`](./effects-spec/14-replay.md) | Receipts are observed evidence, not full formal verification. |
| Typed Model Routing | Shipped | `corvid tour --topic model-routing` | `crates/corvid-vm/src/tests/dispatch.rs` | [`13-model-substrate-shipped.md`](./effects-spec/13-model-substrate-shipped.md) | Does not benchmark model quality automatically. |
| Progressive Refinement | Shipped | `corvid tour --topic progressive-routing` | `crates/corvid-vm/src/tests/dispatch.rs` | [`13-model-substrate-shipped.md`](./effects-spec/13-model-substrate-shipped.md#135-progressive-refinement-slice-e) | Thresholds need calibrated confidence. |
| Ensemble Voting | Shipped | `corvid tour --topic ensemble-voting` | `crates/corvid-vm/src/tests/dispatch.rs` | [`13-model-substrate-shipped.md`](./effects-spec/13-model-substrate-shipped.md#137-ensemble-voting-slice-f) | Custom vote functions need future function values. |
| Jurisdiction And Privacy Routing | Shipped | `corvid tour --topic privacy-routing` | `crates/corvid-types/src/effects.rs` | [`13-model-substrate-shipped.md`](./effects-spec/13-model-substrate-shipped.md#134-regulatory--compliance--privacy-dimensions-slice-d) | Legal compliance still needs operations and audits. |
| Streaming Effects | Shipped | `corvid tour --topic streaming-effects` | `crates/corvid-vm/src/tests/stream.rs` | [`08-streaming.md`](./effects-spec/08-streaming.md) | Provider-native continuation depends on providers. |
| Progressive Structured Streams | Shipped | `corvid tour --topic partial-streams` | `crates/corvid-types/src/tests.rs` | [`08-streaming.md`](./effects-spec/08-streaming.md) | Full native parity remains backend work. |
| Typed Stream Resumption | Shipped | `corvid tour --topic stream-resume` | `crates/corvid-vm/src/tests/stream.rs` | [`08-streaming.md`](./effects-spec/08-streaming.md) | Provider-native session continuation is future adapter work. |
| Declarative Fan-Out / Fan-In | Shipped | `corvid tour --topic stream-fanout` | `crates/corvid-types/src/tests.rs` + `crates/corvid-codegen-cl/tests/parity/stream_fan_out.rs` (both engines agree, every allocation counted: groups in arrival order, a `Float` key grouping `0.0` with `-0.0`, each merge order, sorted numbers, text and decimals, a stream held in a name) + `crates/corvid-codegen-cl/tests/parity/outages.rs` (a source that fails partway is caught by a `try` on both) | [`08-streaming.md`](./effects-spec/08-streaming.md) | The interpreter and native binaries. Lambda extractors wait for function values. Each operation reads its streams to their end before handing over the first item. |
| Proof-Carrying Dimension Registry | Shipped | `corvid tour --topic effect-registry` | `crates/corvid-driver/src/dimension_registry.rs` | [`dimension-artifacts.md`](./effects-spec/dimension-artifacts.md) | Distributes declarations, not executable code. |
| Adversarial Bypass Testing | Shipped | `corvid tour --topic adversarial-tests` | `crates/corvid-driver/src/adversarial.rs` | [`adversarial-taxonomy.md`](./effects-spec/adversarial-taxonomy.md) | Live LLM generation expands but does not replace deterministic gates. |
| Executing File-I/O Surface | Shipped | `corvid tour --topic file-io` | `crates/corvid-runtime/tests/executing_io_tools.rs` + `crates/corvid-runtime/src/io.rs::tests` + `crates/corvid-runtime/tests/replay_quarantine_corpus.rs::replay_blocks_executing_io_*` | [`stdlib/io.md`](./stdlib/io.md) | Confines paths to the configured `[io] root`; does not police what user code does with the contents. |
| Declared HTTP Client | Shipped | `corvid tour --topic http-client` | `crates/corvid-driver/tests/connector_any_host.rs` + `connector_modes.rs` + `connector_json_bodies.rs` + `connector_responses.rs` + `native_connectors.rs` + `crates/corvid-runtime/src/http.rs::tests` + `crates/corvid-runtime/tests/replay_quarantine_corpus.rs::replay_blocks_a_connector_*` | [HTTP client proposal](../proposals/http-client.md) | Every request declares its timeout and redirect policy and runs the always-on SSRF block, the required `[http] allow` allowlist and replay quarantine; runs in native code in `real` and `replay` modes with the same trace; does not police what the program does with a response, and a `circuit_breaker`, streamed, file or protocol operation, mock mode and replay on the other tier stay on the interpreter ([native dispatch](../proposals/native-dispatch.md)). |
| Executing SQLite Surface | Shipped | `corvid tour --topic sqlite` | `crates/corvid-driver/tests/executing_sqlite_through_driver.rs` + `crates/corvid-runtime/src/db.rs::tests` + `crates/corvid-runtime/tests/replay_quarantine_corpus.rs::replay_blocks_executing_db_*` | [`stdlib/db.md`](./stdlib/db.md) | Structural parameter-binding-only (no SQL interpolation path exists; typechecker's `List<DbParam>` + `params_from_iter` together prevent injection) + `[io] root` path confinement reuse + write quarantine on replay + opaque/refcounted `DbHandle` primitive type (user code cannot forge a handle). SQLite only; Postgres path remains envelope-only. |
| Executing JSON Surface | Shipped | `corvid tour --topic json` | `crates/corvid-driver/tests/executing_json_through_driver.rs` + `crates/corvid-driver/tests/typed_json_e2e.rs` + `crates/corvid-codegen-cl/tests/parity/typed_json.rs` + `crates/corvid-runtime/src/json.rs::tests` + `crates/corvid-runtime/tests/replay_quarantine_corpus.rs::replay_does_not_block_executing_json_*` | [`stdlib/json.md`](./stdlib/json.md) | Ships BOTH the opaque-handle shape (for dynamic JSON) AND typed decoding (for typed APIs; `User.from_json(text)` returns `Result<User, JsonError>` through the public JSON mapping, `value.to_json()` encodes). Two RuntimeChecked guarantees: parse-safety (malformed input returns `Result::Err`, never panics) + field-type-safety (shape and accessor mismatches return `Result::Err`, never coerce). The retired `decode_<Type>_from_json` tool convention is a compile error naming the replacement. `from_json`, `from_json_strict` and `to_json` also compile natively through the same mapping, with identical paths, messages and encoded text. `JsonValue` and `JsonBuilder` build natively too, and a `JsonValue` crosses a prompt, a tool, a connector, a route, an action, a job and a table column as the JSON itself. Non-scope: a type with no native form runs on the interpreter (a map with non-String keys, or `Grounded`, whose sources native code does not keep). |
| Typed Tables With Revision-Checked Writes | Shipped | `corvid tour --topic tables` | `crates/corvid-driver/tests/tables_e2e.rs` + `crates/corvid-driver/tests/tables_query.rs` + `crates/corvid-driver/tests/tables_atomic.rs` + `crates/corvid-cli/tests/tables_migrate.rs` + `crates/corvid-types/src/checker/tables.rs` tests | [`tables.md`](./tables.md) | Typed rows, a declared database, and revision-checked `get` / `insert` / `save` / `delete` with typed conflicts; typed `where` / `order_by` / `take` queries that run as one parameterized query and are refused at compile time when the database cannot run them; `corvid migrate plan` creates declared tables and plans changes to them, with declared renames and drops and refusal of anything that would lose data. `atomic:` blocks commit table writes together or not at all, refusing at compile time anything the database cannot undo. Money, time and `Bytes` columns compare exactly on both engines (`crates/corvid-driver/tests/tables_exact_columns.rs`, `tables_binary_columns.rs`), and indexes are derived from the module's queries and planned with the migrations (`indexes_follow_the_queries` in `tables_migrate.rs`). The same program runs on SQLite or Postgres, with the Postgres connection string from the environment and TLS declared. Non-scope: comparisons inside JSON-stored columns, conditions under `or` or `not` using an index, MySQL, and table queries and `atomic:` in native code are on the [backend and AI roadmap](../backend-ai-roadmap.md). Table operations replay from the trace. |
| Application Contract → OpenAPI + AI metadata | Shipped | `corvid tour --topic application-surface` | `crates/corvid-abi/src/app_contract.rs` + `openapi.rs` + `corvid_ai.rs` tests | [`inventions.md`](#the-application-surface) | Describes the public surface (routes, agents, types, capabilities); does not execute it. The AI-native metadata is Corvid-specific and rides alongside a clean standard OpenAPI document. |
| Typed Errors Across The Boundary | Shipped | `corvid contract openapi` on a `Result<T, E>` route or action | `crates/corvid-abi/src/app_contract.rs` (`error_enum_variants_*`) + `openapi.rs` (`a_returned_error_is_listed_with_the_status_both_servers_answer`) + `ts_client.rs` and `sdk_gen/python_client.rs` (`a_call_that_can_return_an_error_*`) + `crates/corvid-cli/tests/a_json_route_that_returns_an_error_answers_its_status.rs` (both servers and `/openapi.json`) | [`inventions.md`](#typed-errors-that-reach-the-frontend) | A returned `Err` is answered `422`, or `409` for a conflict, by both servers, listed so in OpenAPI and the contract, and read as the typed `Err` by the TypeScript and Python clients. A variant's `@status` is answered by both servers and listed (`crates/corvid-cli/tests/an_error_case_is_answered_with_its_status.rs`). The frontend's exhaustiveness is the client's, enabled by the contract. |
| Uploads + Cursor Pagination | Shipped | `corvid contract openapi` | `crates/corvid-abi/src/app_contract.rs` + `openapi.rs` (upload + page tests) | [`inventions.md`](#the-application-surface) | HTTP-boundary types (`Upload<Format>`, `Page<Item>`); native codegen refuses to lower them (serve/interpreter tier). |
| Identity, Safe By Construction | Shipped | `corvid check` on an `identity` block | `crates/corvid-abi/src/app_contract.rs` (identity + auth-route + linking tests) + `corvid-types` `check_identity` | [`inventions.md`](#identity-safe-by-construction) | Insecure session config is a compile error absent a loud opt-out; account-linking never silently merges by email. Route mounting in `corvid serve` is a serve-integration follow-up; the storage-layer OAuth crypto ships in `corvid-runtime/src/auth`. |
| Connector Token ≠ Login Session | Shipped | `corvid contract list --kind connector` | `crates/corvid-connector-runtime/src/auth.rs` (`login_session_credential_*`, `per_user_*`) | [`core-semantics.md`](./core-semantics.md) (`connector.per_user_token_separate_from_session`) | Runtime refuses a login-session credential at the connector boundary; per-user connectors require the end-user actor. |
| Auth Safe-Defaults Are Unbypassable | Shipped | run `crates/corvid-runtime/src/jwt_verify/mock_idp.rs` tests | `mock_idp.rs` (`every_mutated_token_is_refused`, `byte_fuzz_never_panics_and_never_forges`) | [`core-semantics.md`](./core-semantics.md) (`auth.jwt_tamper_and_fuzz_resistant`) | A mock IdP whose only verifiable token is the correct one; six source-bypass mutators + a 2000-input byte-fuzz. |
| Typed SDKs In Four Languages | Shipped | `corvid generate sdk --language ts\|swift\|kotlin\|python` | `crates/corvid-abi/src/ts_client.rs` + `sdk_gen` tests + `crates/corvid-abi/tests/python_sdk_round_trip.rs` + `crates/corvid-abi/tests/compiled_sdk_round_trip.rs` | [`inventions.md`](#the-application-surface) | One contract → typed models everywhere; the TS target is a full client (shipped `@corvid-lang/client`), the others are typed models that read and write the public JSON mapping, including sum types, `Result`, `JsonError` and pages, + a transport scaffold. Non-scope: the Swift, Kotlin and Python transports are stubs. |
| Universal Dev Console | Shipped | `corvid dev` | `crates/corvid-abi/src/dev_console.rs` tests | [`inventions.md`](#the-application-surface) | One self-contained, contract-driven console for every app; execution targets a running `corvid serve`. |
| React Hooks + Frontend Scaffold | Shipped | `corvid generate frontend --framework react` | `sdk/typescript/react` (tsc-checked) + `crates/corvid-abi/src/frontend_gen.rs` tests | [`inventions.md`](#the-application-surface) | Generic hooks specialized by the generated types + prototype components + a runnable starter; scaffolds you own, not product UI. |
| Route Execution (path/query/body) | Shipped | `corvid serve examples/orders_api/src/main.cor` | `crates/corvid-cli/src/serve_cmd/run_route.rs` + `crates/corvid-cli/src/serve_cmd/reply.rs` + `crates/corvid-cli/tests/serve_smoke.rs` | [`inventions.md`](#the-complete-application-runtime) | Every declared route shape runs its handler body through the interpreter (path params, query structs, typed JSON bodies); malformed boundary input is a structured 400. Native-tier parity is later work. |
| Contract Closure (refuse-to-start) | Shipped | `corvid serve` on a route the tier can't serve | `crates/corvid-driver/src/contract_closure.rs` tests + `crates/corvid-cli/tests/serve_smoke.rs::serve_enforces_a_requires_authenticated_route_instead_of_refusing_to_start` | [`core-semantics.md`](./core-semantics.md) (`contract.runtime_closure`) | The backend refuses to start (E5204) when it advertises a route it cannot execute; grew in lockstep with the runtime (each capability was turned on as it was built), and the interpreter tier is now complete. The mechanism still guards future capabilities + the native tier. |
| Streaming Route Responses (SSE) | Shipped (one protocol with the generated client) | `corvid serve` a `Stream<T>` route, then `curl -N` it; `python scripts/verify_generated_route_stream.py --cli target/debug/corvid` | `crates/corvid-cli/tests/serve_smoke.rs::serve_streams_a_stream_route_as_server_sent_events`, `::a_route_stream_sends_typed_items_and_a_sanitized_failure`, `scripts/verify_generated_route_stream.py` | [`stream-failures.md`](../proposals/stream-failures.md) | A `Stream<T>` route flushes each item as a `chunk` event and ends with `completed` (`null`) or `failed` (`{error, detail}`, sanitized); the generated client's `api.route(...)` reads it as typed `RouteEvent`s, with a lost connection as `interrupted`. Only streaming routes are generated route calls so far. Provider-native session continuation remains adapter work. |
| File Uploads (multipart) | Shipped | `corvid serve` an `Upload<Format>` route, then `curl -F` it | `crates/corvid-cli/tests/serve_smoke.rs::serve_parses_a_multipart_upload_and_enforces_mime` | [`inventions.md`](#the-complete-application-runtime) | An `Upload<Format>` body is parsed from multipart with accepted-MIME + max-size enforcement (400 on violation), read via `body.text()`/`bytes()`/`filename()`/`content_type()`/`size()` methods. Interpreter tier buffers the whole body; streaming large uploads is later work. |
| Cursor Pagination (Page envelope) | Shipped | `corvid serve` a `Page<Item>` route, then GET it | `crates/corvid-cli/tests/serve_smoke.rs::serve_returns_a_page_cursor_envelope` | [`inventions.md`](#the-complete-application-runtime) | `Page(items, next_cursor)` builds the `{items, next_cursor, has_more}` envelope (`has_more` derived, cursor unwrapped from `Option`); the incoming cursor is read from the route's typed query struct. |
| Reversibility-Guarded Parallel Cancellation | Shipped | `corvid tour --topic parallel-cancellation` | `crates/corvid-vm/src/tests/parallel.rs` (rule + replay-reproduction + adversarial) | [`core-semantics.md`](./core-semantics.md) (`parallel.cancellation_reversibility`) | A `parallel:` block fails fast, but a branch past a non-reversible effect boundary is never cancelled; live cancellation is recorded per arm and Substitute-mode replay reproduces it deterministically (cancelled arm stops at its recorded boundary, shielded arm reaches its terminal, non-cancelling blocks byte-identical). Cooperative at tool-dispatch boundaries, not preemptive. |
| First-Login Provisioning Is A Compile-Time Decision | Shipped | `corvid tour --topic oauth-login` | `crates/corvid-cli/src/serve_auth/routes.rs` (`callback_tests`: open provisions+recognises, invited gate, reused-state / nonce-mismatch / tampered-token refused, userinfo) + `crates/corvid-cli/tests/serve_smoke.rs::serve_mounts_the_oauth_login_surface_and_redirects_to_the_provider` + `crates/corvid-abi/src/app_contract.rs::identity_with_oauth_provider_but_no_provisioning_is_rejected` | [`inventions.md`](#first-login-is-an-explicit-compile-time-decision) | An `identity` block auto-mounts the login surface (PKCE + single-use state + nonce + JWKS/userinfo verify + safe cookie); omitting the first-login `provisioning:` policy is a compile error (E5210). Identity is keyed server-side on `(issuer, subject)` / `(provider, user_id)`, never email. Durable `approval_required` provisioning is a later slice. |
| Verified Provider Protocols | Shipped | `corvid tour --topic verified-provider-protocols` / `corvid connectors simulate <file>` | `crates/corvid-driver/tests/protocol_lifecycle.rs` (submit-once + id-bound-from-typed-response + terminal-only return; resume never re-submits; `Retry-After` slows the declared cadence; breaker tolerates then trips; cancel compensates through the declared endpoint; recorded lifecycle replays with the provider gone; a gapped recording refuses at the gap; a changed protocol refuses or resumes with ZERO re-submits) + `crates/corvid-runtime/src/protocol.rs` (transition engine, binding conventions, resume verdicts, fingerprint stability) + `crates/corvid-runtime/src/protocol_simulate.rs` + `crates/corvid-cli/tests/connectors_simulate.rs` + `crates/corvid-abi/src/ts_client.rs` (typed state union) | [`inventions.md`](#verified-provider-protocols) | A declared `async:` block becomes a durable, budget-bounded, replayable state machine: intent checkpointed before submit, job id bound only from the decoded response, terminal-only return, governed cadence, honest cancellation (compensate/detach), lifecycle replay with strict no-real-fallback, and required `on_protocol_change` with derived graph fingerprints. Exactly-once is provider-visible: the declared idempotency: intent via header sends the intent key on the submit (omission = compile error), the key identifies the LOGICAL invocation (callsite + execution ordinal, so identical arguments are not conflated), and the deadline is measured from intent creation so restarts cannot extend it. A malformed response can still fail after the provider has created a job. |
| Protocol-Typed Connectors | Shipped | `corvid tour --topic connectors` | `crates/corvid-driver/tests/connector_modes.rs` (mock/real/replay, status→typed-error, rate-limit, secret-never-in-trace, real-without-credential) + `crates/corvid-runtime/src/connectors.rs` (request-builder: secret-only-in-header, unresolved-secret-named) + `crates/corvid-types/src/tests.rs` (`on_status_*` coherence) | [`inventions.md`](#protocol-typed-connectors) | Declared connectors run mock/real/replay from one file; credentials are `secret(...)` refs never in IR/trace, mode has no default (omission = compile error / startup refusal), `on status -> Variant` gives typed `Result` errors. For asynchronous operations, see Verified Provider Protocols above. |
| Route Authorization Enforced Before The Handler | Shipped | `corvid tour --topic route-authorization` | `crates/corvid-runtime/tests/route_authz.rs` (forged cookie, expired/revoked session, cross-tenant, CSRF mismatch, authenticated-but-insufficient, permission-union, stale-role-after-revocation) + `crates/corvid-cli/tests/serve_smoke.rs::a_role_gated_route_allows_the_right_role_and_denies_others` (live: admin 200, plain 403, anonymous 401) + `::serve_enforces_a_requires_authenticated_route_instead_of_refusing_to_start` + `crates/corvid-runtime/src/auth/roles.rs` tests | [`core-semantics.md`](./core-semantics.md) (`contract.runtime_closure`) | A `requires authenticated\|role\|permission` route resolves the session to a verified typed `actor` and enforces tenant + role + permission (set membership + permission union) and CSRF double-submit on mutations BEFORE the handler or any effect runs — 401 unauthenticated, 403 under-privileged. The actor is only ever the authenticated one, never request-supplied. This closed the last Contract Closure gap. |
| Complete Source-Declared Approval Policy | Shipped | `corvid check` an approval-capable served route | `corvid-syntax::server_approval_route_*` + `corvid-types::approval_route_*` + `corvid-abi::approval_route_surfaces_its_complete_runtime_policy` + `serve_smoke::approval_decisions_reject_every_unauthorized_path` | [`core-semantics.md`](./core-semantics.md) (`approval.policy_clause_static_check`) | All six policy fields are mandatory and compile into the queue. Runtime proves exact role + permission + tenant + CSRF + separation of duties; Corvid proves policy completeness and enforcement, not whether a human's decision is wise. |
| One Action for People and Assistants | Shipped | `corvid tour --topic shared-actions`, then `corvid serve` it | `scripts/verify_generated_live_client.py` (authenticated form and SDK over WebSocket, validation, approval and a lost mutation reply), `crates/corvid-cli/tests/serve_actions.rs` (JSON and form callers, `form_for`/`button_for` browser forms, `/mcp` confirm and allow, grants: cap, source mode, revoke) + `crates/corvid-driver/tests/action_forms.rs` + `crates/corvid-driver/tests/assistant_authority.rs` + `crates/corvid-driver/tests/shared_actions.rs` | [`shared-actions.md`](../proposals/shared-actions.md), [`assistant-authority.md`](../proposals/assistant-authority.md) | One `action` declaration serves the form, the button, `POST /actions/<name>`, the typed client and `/mcp`. `assistants: allow` runs in the person's session or through a grant, and every call is checked against the grant, the source and the person's current authority. Non-scope: native builds refuse a `Caller` parameter for now. |
| The Agent Graph, Drawn from the Code | Shipped | `corvid tour --topic agent-graph`, then `corvid graph` it (`--format mermaid`, `--format json`) | `crates/corvid-driver/tests/agent_graph.rs` (approvals, call sites, dangerous tools, loop bounds, unbounded loops, entry choice, never-reached, the JSON document round trip) + `crates/corvid-cli/tests/graph_cmd.rs` (all three forms, refusal) | [`agent-graph.md`](./agent-graph.md) | The graph is the cost tree `@budget` checks, so its steps and numbers are the budget's. Routes and `live` declarations are roots, and an action lists its route, policy, assistant offer and the forms that call it. Table operations are steps, schedules are roots, and calls into imported modules are followed and located in their own file. Non-scope: a run's actual path (`corvid trace lineage`); an imported module's own entry points. |
| Ask the Compiler, Not the Text | Shipped | `corvid tour --topic compiler-questions`, then `corvid mcp serve` with an MCP client | `crates/corvid-driver/tests/callers.rs` (a form, a button and an assistant exposure for one action; calls from other modules through an alias and a `use`; a `mock` of a tool in both spellings, and calls in a mock's body and a fixture; an unknown name refused with near matches) + `crates/corvid-driver/tests/change_impact.rs` (a changed action input lists its form and assistant exposure; a narrower input is a breaking contract change; a change that breaks compiling still lists its callers; added, removed and module changes; a changed tool names the test file that mocks it) + `crates/corvid-cli/tests/compiler_mcp.rs` (a recorded session: initialize, tools/list, each tool, errors; `impact_of_change` against a real commit; `effects_of` names an approval, the dangerous tool it guards and the worst-case cost) | [`compiler-questions-for-coding-ais.md`](../proposals/compiler-questions-for-coding-ais.md) | Read-only: the server never writes a file, runs a program or calls a model. `callers_of` reads the resolver's bindings across the module graph. `effects_of` reads the graph `corvid graph` draws, so its cost is `@budget`'s. Non-scope: writing code. |
| Calcs the Compiler Runs | Shipped on the interpreter (`calc` declarations, calcs run at compile time, and a calc rule on a route's and an action's input). A calc rule runs in native code where a value is built or a field assigned (`crates/corvid-driver/tests/calc_rules_native.rs` runs each case on both engines), and on a route's and an action's input in a built server (`crates/corvid-cli/tests/native_route_calc_rules.rs` compares both servers). A calc rule on any other value native code decodes, on parameters and in the browser is refused by name until built | `corvid tour --topic calc`, then `corvid check` a file that calls a calc with constants | `crates/corvid-driver/tests/calcs_at_compile_time.rs` (each certain failure through a calc; a call with a run-time value compiles; a long loop, an endless loop and a million-deep recursion compile with a note; diagnostics repeat exactly) + `crates/corvid-driver/tests/calc_refinements.rs` (every construction form held to its rule; the author's message; a constant refused at compile time; malformed rules; the native refusal) + `crates/corvid-cli/tests/serve_calc_rules.rs` (a JSON body, a form, a query string and an action's input held to their rules on a running server, with the field, rule and message) + `crates/corvid-vm/src/tests/constant_eval.rs` (the step budget and depth limit) + `crates/corvid-driver/tests/constant_arithmetic.rs` | [`pure-functions-as-a-headline.md`](../proposals/pure-functions-as-a-headline.md), [`calcs-at-compile-time.md`](../proposals/calcs-at-compile-time.md), [`calc-refinements.md`](../proposals/calc-refinements.md) | The compiler runs the interpreter, so its answer is the program's own. Limits are counted steps. Non-scope: names bound to constants; substituting the computed value; a calc rule on a value decoded outside a request (`from_json` and a table's row refuse every value on both engines; a tool's or a model's answer and a job's argument are refused for native code). |
