# Invention catalog

Each Corvid invention with its example, specification, tour, roadmap entry, proof and non-scope. The table below lists them at a glance; the rest of the page holds the full text. The [proof matrix](./inventions.md) lists the same inventions with their tests.

## At a glance

| Area | Invention | Try it |
| --- | --- | --- |
| The Application Surface | [Define Once, Get Everything](#define-once-get-everything) | `corvid tour --topic application-surface` |
| The Complete Application Runtime | [The Backend Proves Its Own Contract, Or Refuses To Start](#the-backend-proves-its-own-contract-or-refuses-to-start) | `corvid tour --topic contract-closure` |
| The Complete Application Runtime | [Cancel Fast, But Never Past a Point of No Return](#cancel-fast-but-never-past-a-point-of-no-return) | `corvid tour --topic parallel-cancellation` |
| The Complete Application Runtime | [OAuth Login That's Safe By Construction](#oauth-login-thats-safe-by-construction) | `corvid tour --topic oauth-login` |
| The Complete Application Runtime | [Protocol-Typed Connectors](#protocol-typed-connectors) | `corvid tour --topic connectors` |
| The Complete Application Runtime | [Verified Provider Protocols](#verified-provider-protocols) | `corvid tour --topic verified-provider-protocols` |
| The Complete Application Runtime | [Typed Tables With Revision-Checked Writes](#typed-tables-with-revision-checked-writes) | `corvid tour --topic tables` |
| The Complete Application Runtime | [One Action for People and Assistants](#shared-actions) | `corvid tour --topic shared-actions` |
| Safety At Compile Time | [Approve Before Dangerous](#approve-before-dangerous) | `corvid tour --topic approve-gates` |
| Safety At Compile Time | [Dimensional Effects](#dimensional-effects) | `corvid tour --topic dimensional-effects` |
| Safety At Compile Time | [`Grounded<T>` Provenance](#groundedt-provenance) | `corvid tour --topic grounded-values` |
| Safety At Compile Time | [Strict Citation Contracts](#strict-citation-contracts) | `corvid tour --topic strict-citations` |
| Safety At Compile Time | [Provenance Propagation + `@grounded_pure`](#provenance-propagation--grounded_pure) | `corvid tour --topic provenance-propagation` |
| Safety At Compile Time | [Compile-Time Budgets](#compile-time-budgets) | `corvid tour --topic cost-budgets` |
| Safety At Compile Time | [Confidence Gates](#confidence-gates) | `corvid tour --topic confidence-gates` |
| Safety At Compile Time | [Secrets That Never Reach a Trace, a Prompt or a Log](#secrets-that-never-reach-a-trace-a-prompt-or-a-log) | `corvid tour --topic secrets` |
| AI-Native Ergonomics | [AI-Native Keywords](#ai-native-keywords) | `corvid tour --topic language-keywords` |
| AI-Native Ergonomics | [Trace-Aware Evals](#trace-aware-evals) | `corvid tour --topic eval-traces` |
| AI-Native Ergonomics | [Local Models With Checked Tensors](#local-models-with-checked-tensors) | `corvid tour --topic local-models` |
| AI-Native Ergonomics | [Malformed Output Cannot Happen](#malformed-output-cannot-happen) | `corvid tour --topic constrained-generation` |
| AI-Native Ergonomics | [Embeddings That Know Their Model](#embeddings-that-know-their-model) | `corvid tour --topic embeddings` |
| AI-Native Ergonomics | [Transcripts That Cannot Give Orders](#transcripts-that-cannot-give-orders) | `corvid tour --topic speech-to-text` |
| AI-Native Ergonomics | [Fan Out Within a Written Limit](#fan-out-within-a-written-limit) | `corvid tour --topic dynamic-fan-out` |
| AI-Native Ergonomics | [Overnight AI Work, Paid For Once](#overnight-ai-work-paid-for-once) | `corvid tour --topic batch-requests` |
| AI-Native Ergonomics | [Every Kind of Model, One Declaration](#every-kind-of-model-one-declaration) | `corvid tour --topic every-kind-of-model` |
| AI-Native Ergonomics | [Replay And Receipts](#replay-and-receipts) | `corvid tour --topic replay-receipts` |
| AI-Native Ergonomics | [Effect-Audited Skills](#effect-audited-skills) | — |
| AI-Native Ergonomics | [Typed MCP In One Command](#typed-mcp-in-one-command) | — |
| AI-Native Ergonomics | [Prompt Injection Is a Compile Error](#prompt-injection-is-a-compile-error) | `corvid tour --topic injection-taint` |
| AI-Native Ergonomics | [Replay-Safe Secret Access](#replay-safe-secret-access) | `corvid tour --topic replay-safe-secrets` |
| AI-Native Ergonomics | [Provenance-Keyed Cache](#provenance-keyed-cache) | `corvid tour --topic provenance-cache` |
| AI-Native Ergonomics | [Governed Cron](#governed-cron) | — |
| AI-Native Ergonomics | [Replay Quarantine For Durable Jobs](#replay-quarantine-for-durable-jobs) | `corvid tour --topic replay-quarantine` |
| Adaptive Routing | [Typed Model Routing](#typed-model-routing) | `corvid tour --topic model-routing` |
| Adaptive Routing | [Progressive Refinement](#progressive-refinement) | `corvid tour --topic progressive-routing` |
| Adaptive Routing | [Ensemble Voting](#ensemble-voting) | `corvid tour --topic ensemble-voting` |
| Adaptive Routing | [Jurisdiction And Privacy Routing](#jurisdiction-and-privacy-routing) | `corvid tour --topic privacy-routing` |
| Streaming | [Streaming Effects](#streaming-effects) | `corvid tour --topic streaming-effects` |
| Streaming | [Progressive Structured Streams](#progressive-structured-streams) | `corvid tour --topic partial-streams` |
| Streaming | [Typed Items As The Model Writes Them](#typed-items-as-the-model-writes-them) | `corvid tour --topic typed-item-streams` |
| Streaming | [Typed Stream Resumption](#typed-stream-resumption) | `corvid tour --topic stream-resume` |
| Streaming | [Declarative Fan-Out / Fan-In](#declarative-fan-out--fan-in) | `corvid tour --topic stream-fanout` |
| Verification | [Proof-Carrying Dimension Registry](#proof-carrying-dimension-registry) | `corvid tour --topic effect-registry` |
| Verification | [Adversarial Bypass Testing](#adversarial-bypass-testing) | `corvid tour --topic adversarial-tests` |
| Verification | [Executing File-I/O Surface](#executing-file-io-surface) | `corvid tour --topic file-io` |
| Verification | [Declared HTTP Client](#declared-http-client) | `corvid tour --topic http-client` |
| Verification | [Executing SQLite Surface](#executing-sqlite-surface) | `corvid tour --topic sqlite` |
| Verification | [Executing JSON Surface (Opaque + Typed)](#executing-json-surface-opaque--typed) | `corvid tour --topic json` |
| Verification | [Governed Retrieval](#governed-retrieval) (retired: use typed tables) | `corvid tour --topic governed-retrieval` |
| Verification | [MCP With Governance](#mcp-with-governance) | — |
| Verification | [Governed Concurrency](#governed-concurrency) | — |
| Verification | [Executing Time & Randomness Surface](#executing-time--randomness-surface) | `corvid tour --topic deterministic-time` |
| Verification | [The Agent Graph, Drawn from the Code](#the-agent-graph-drawn-from-the-code) | `corvid tour --topic agent-graph` |
| Verification | [Ask the Compiler, Not the Text](#ask-the-compiler-not-the-text) | `corvid tour --topic compiler-questions` |
| Verification | [Calcs the Compiler Runs](#calcs-the-compiler-runs) | `corvid tour --topic calc` |

## Verifiable Launch Surface

Corvid's strongest production claim is not prose; it is a signed cdylib
workflow that emits externally checkable artifacts:

```bash
cargo run -q -p corvid-cli -- build app.cor --target=cdylib --sign=key.hex
cargo run -q -p corvid-cli -- claim --explain target/release/libapp.so --key pub.hex --source app.cor
cargo run -q -p corvid-abi-verify -- --source app.cor target/release/libapp.so
cargo run -q -p corvid-cli -- receipt verify-abi target/release/libapp.so --key pub.hex
```

Those commands are the public claim boundary:

- `corvid build --sign` refuses to sign when source-declared contracts are not covered by registered, non-`out_of_scope` guarantee ids.
- The cdylib embeds `CORVID_ABI_DESCRIPTOR` and, when signed, `CORVID_ABI_ATTESTATION`.
- `corvid claim --explain` prints the descriptor-carried guarantee ids, signing-key fingerprint, and source/binary descriptor agreement when `--key` and `--source` are supplied.
- `corvid-abi-verify` rebuilds the ABI descriptor from source through a separate process and byte-compares it with the cdylib's embedded `CORVID_ABI_DESCRIPTOR` (catches post-link tampering and build-cache drift; full second-implementation TCB shrinkage is post-v1.0).
- `corvid receipt verify-abi` verifies the DSSE attestation and descriptor match.

For the exact trust boundary and non-goals, read [docs/security/model.md](../../docs/security/model.md). For the canonical guarantee table, read [docs/reference/core-semantics.md](../../docs/reference/core-semantics.md).

Run the shipped invention tour:

```bash
cargo run -q -p corvid-cli -- tour --list
cargo run -q -p corvid-cli -- tour --topic approve-gates
```

The tour demos are compiler-checked in CI-style tests, so the catalog below is not detached marketing copy.

## Invention Catalog

Each entry has a runnable tour topic, a spec link, a roadmap pointer, a test pointer, and an explicit non-scope. Corvid should be ambitious, but every claim below is tied to shipped source.

### Safety At Compile Time

#### Approve Before Dangerous

Dangerous tools are not hidden behind decorators. The compiler requires an explicit approval boundary before irreversible actions.

This makes "approval happened before action" a type/effect property instead of a runtime best effort.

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

Spec: [typing rules](../../docs/internals/effect-spec/03-typing-rules.md)
Tour: `corvid tour --topic approve-gates`
Proof: [approval checker tests](../../crates/corvid-types/src/lib.rs)
Non-scope: Corvid proves the approval boundary exists; it does not decide whether approval is morally or legally correct.

For served applications, an approval boundary also requires a verified requester and a complete route policy. If a route can reach `approve`—directly or through called agents—but omits `requires authenticated` or any `@approval(...)` field, the compiler rejects it. Reviewer role, risk, data class, expiry, cost ceiling, and reversibility come from source and travel through the Application Contract into the queue; `serve` invents none of them. At decision time Corvid verifies that the reviewer holds the exact declared role plus `approvals.decide`, in the same tenant, with valid CSRF, and is not the requester.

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

#### Dimensional Effects

Effects are not flat tags. Cost, trust, reversibility, data, latency, confidence, and user-defined dimensions compose through their own algebra.

That lets the compiler reason about AI workflows as resource- and authority-carrying programs, not just function calls.

```corvid
effect llm_call:
    cost: $0.05
    trust: autonomous

prompt summarize(text: String) -> String uses llm_call:
    "Summarize {text}"

@budget($0.10)
@trust(autonomous)
agent summarize_twice(text: String) -> String:
    first = summarize(text)
    return summarize(first)
```

Spec: [composition algebra](../../docs/internals/effect-spec/02-composition-algebra.md)
Tour: `corvid tour --topic dimensional-effects`
Proof: [effect composition tests](../../crates/corvid-types/src/effects.rs)
Non-scope: Declared effects are compiler contracts; external providers still need operational verification.

#### Grounded<T> Provenance

`Grounded<T>` means the value must flow from a retrieval source. The typechecker rejects grounded returns without a provenance chain.

At runtime the value carries its provenance, so later prompts and traces can inspect where the answer came from.

```corvid
effect retrieval:
    data: grounded

tool fetch_doc(id: String) -> Grounded<String> uses retrieval

agent research(id: String) -> Grounded<String>:
    return fetch_doc(id)
```

Spec: [grounding](../../docs/internals/effect-spec/05-grounding.md)
Tour: `corvid tour --topic grounded-values`
Proof: [grounded effect tests](../../crates/corvid-types/src/effects/grounded.rs)
Non-scope: Grounding proves source linkage, not that the source itself is true.

#### Strict Citation Contracts

A prompt can name the grounded context it must cite. The compiler proves the cited parameter is grounded, and runtime checks the model response.

That turns "please cite your sources" from prompt text into a checked contract.

```corvid
prompt answer(ctx: Grounded<String>) -> Grounded<String>:
    cites ctx strictly
    "Answer from {ctx}"
```

Spec: [grounding and citation contracts](../../docs/internals/effect-spec/05-grounding.md)
Tour: `corvid tour --topic strict-citations`
Proof: [VM citation tests](../../crates/corvid-vm/src/tests/dispatch.rs)
Non-scope: Citation checks textual evidence, not the truth of the cited document.

#### Provenance Propagation + `@grounded_pure`

Grounded values stay grounded as they flow through ordinary code. Join a `Grounded<String>` with another grounded value or with text written in the program, pass it as a call argument, return it through a branch — the wrapper carries through and the runtime delivers what the type promises.

Mark an agent `@grounded_pure` and the compiler refuses to launder. Every silent `Grounded<T> -> T` coercion, every `.unwrap_discarding_sources()`, every call into an agent that isn't itself `@grounded_pure` — all rejected at compile time. The moat composes through the call graph the same way `@deterministic` does.

```corvid
effect retrieval:
    data: grounded

prompt audit() -> String uses retrieval:
    "Audit"

# A literal is the program's own text, so `"Summary: " + tail` is a
# `Grounded<String>`. A value with no source in its place would not be.
@grounded_pure
agent run() -> Grounded<String>:
    tail = audit()
    return "Summary: " + tail
```

Spec: [grounded propagation design](../../docs/meta/grounded-propagation-design.md)
Tour: `corvid tour --topic provenance-propagation`
Proof: [proof tests + corpus fixtures](../../crates/corvid-types/src/tests.rs) (`grounded_pure_*` + `tests/corpus/combined_all.cor`, `tests/corpus/legacy_grounded_coercion.cor`)
Non-scope: `@grounded_pure` forbids laundering inside an agent's body; it does not validate that the cited source is truthful (citation contracts handle one layer; trust in the upstream retrieval is the operator's responsibility).

#### Compile-Time Budgets

`@budget` is a static constraint over composed declared cost. The compiler rejects workflows whose worst-case cost exceeds the bound. An answer is counted at the `max_tokens` its request carries: the prompt's, else its model's own. Where it cannot work out a worst case (a call with no `max_tokens` from its prompt or its model, text with no longest length, the deployment's default model), it says so on the `@budget` line with warning `W0252`, naming each reason, and the budget is held while the program runs.

Cost becomes part of the program contract instead of a surprise on the provider invoice.

```corvid
effect cheap_call:
    cost: $0.05

prompt classify(text: String) -> String uses cheap_call:
    "Classify {text}"

@budget($0.10)
agent bounded(text: String) -> String:
    first = classify(text)
    return classify(first)
```

Spec: [cost budgets](../../docs/internals/effect-spec/07-cost-budgets.md)
Tour: `corvid tour --topic cost-budgets`
Proof: [cost analysis tests](../../crates/corvid-types/src/effects/cost.rs)
Non-scope: Static budgets use declared costs; provider billing reconciliation is still an operational concern.

#### Confidence Gates

Confidence is a first-class dimension with weakest-link composition. Agents can require a floor before acting autonomously.

Low-confidence paths can route into approval instead of silently pretending every model answer is equally reliable.

The compiler knows which values came from a model: a prompt's answer is `Uncertain<T>`, what is computed from it stays uncertain, and a program reads the number with `value.confidence()`. On the interpreter today; native code is [planned](../proposals/confidence-on-values.md).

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

Spec: [confidence gates](../../docs/internals/effect-spec/06-confidence-gates.md)
Tour: `corvid tour --topic confidence-gates`
Proof: [minimum confidence tests](../../crates/corvid-types/src/tests.rs)
Non-scope: Confidence only means something when model adapters report calibrated signals.

#### Secrets That Never Reach a Trace, a Prompt or a Log

A `Secret` is sensitive text, such as a webhook signing key, a password or an API token, that the program can use but never reveal. `secret(name)` from `std/secrets` reads one from the environment. Two secrets compare with `==` in constant time, a secret keys an HMAC (`body.utf8().hmac_sha256(key)`) without its text becoming a value, and a secret can be passed to the tool that needs it, alone or inside a record.

Every other way the text could leave the program is a compile error that says why: no method returns it (`to_string`, `to_json`), it never mixes with text, it has no JSON form, and no route, store field, table column, prompt, connector operation, `ask`, `choose` or `main` signature may hold it, directly or in a record field. A tool that takes a `Secret` receives the text, while every record of the call holds `<redacted>` in that position: the trace, approvals, the step debugger, replay and the exports built from the trace. Replay re-reads the secret from the environment and matches the redacted argument, so a recorded run replays although the trace never held the text. The application contract leaves every secret field out, so no client or SDK has one to read.

A key the program issues is a `Secret` from the moment it exists: `random_token(32)` from `std/crypto` records `<redacted>`, the owner receives it through a tool that takes a `Secret`, and the program keeps only `hash_password(key, owasp_2023())`, an Argon2id hash at a declared cost. `presented.verify_password(hash)` checks one in constant time and is pure. Replay has no token to substitute, so it draws a fresh one and warns.

```corvid
import "std:secrets" use secret
import "std:crypto" use random_token, hash_password, owasp_2023

tool sign_webhook(key: Secret, body: String) -> String
tool deliver_key(owner: String, key: Secret) -> Bool

agent signature(body: String) -> Result<String, String>:
    key = secret("WEBHOOK_KEY")?
    return Ok(sign_webhook(key, body))

agent issue_api_key(owner: String) -> String:
    key = random_token(32)
    delivered = deliver_key(owner, key)
    return hash_password(key, owasp_2023())
```

Spec: [Cryptography: secrets](../../docs/reference/cryptography.md#secrets)
Tour: `corvid tour --topic secrets`
Roadmap: Cryptography in [backend-ai-roadmap.md](../backend-ai-roadmap.md)
Proof: [checker refusals](../../crates/corvid-types/src/tests/secrets.rs), [interpreter tests](../../crates/corvid-vm/src/tests/secrets.rs), [trace and replay end to end](../../crates/corvid-driver/tests/secret_values.rs), [webhook verification with a secret signing key](../../crates/corvid-driver/tests/webhook_verification.rs), [tokens and passwords end to end](../../crates/corvid-driver/tests/tokens_and_passwords.rs)
Non-scope: in native code, a secret cannot yet reach a tool of the program's own, and a library's exported agents never take or return one; secrets come from the environment and `random_token`, not from a request body; a tool's own handling of the text it receives is outside the program. Showing a new key once in a route response is a roadmap item, and an encrypted table column is on the [backend and AI roadmap](../backend-ai-roadmap.md).

### AI-Native Ergonomics

#### AI-Native Keywords

`agent`, `tool`, `prompt`, `effect`, `approve`, `model`, `eval`, and streaming constructs are syntax the compiler understands.

The language stays general-purpose, but the AI boundaries are visible instead of buried in framework calls.

```corvid
model local:
    capability: basic

prompt say(name: String) -> String:
    requires: basic
    "Hello {name}"

agent hello(name: String) -> String:
    return say(name)
```

Spec: [dimensional syntax](../../docs/internals/effect-spec/01-dimensional-syntax.md)
Tour: `corvid tour --topic language-keywords`
Proof: [parser tests](../../crates/corvid-syntax/src/parser/tests.rs)
Non-scope: Keywords do not replace ordinary application code; they expose AI-specific boundaries to the compiler.

#### Trace-Aware Evals

Corvid evals can assert process, not just output. They can check that an agent called, approved, ordered, and spent as intended.

This targets the failure mode where an AI system gets the right answer through the wrong process.

```corvid
agent always_refund() -> Bool:
    return true

eval refund_accuracy:
    result = always_refund()
    assert result == true
```

Spec: [verification](../../docs/internals/effect-spec/12-verification.md)
Tour: `corvid tour --topic eval-traces`
Proof: [eval assertion tests](../../crates/corvid-types/src/lib.rs)
In the build: `corvid test` runs a file's evals from its recorded answers, with no key, gives each a score, and fails when one falls below the committed baseline (`corvid test --update-baseline`); see [evals in the build](./evals.md).
Non-scope: evals run on the interpreter, not natively; a live run (`--live`) is reported, not compared with the baseline.

#### Local Models With Checked Tensors

A model file runs in-process, with no Python and no network, and its inputs and outputs are typed from the file. A tensor of the wrong shape is a compile error, a changed file is refused against its `hash:` pin, `@budget` charges the call, and a replay answers it without loading the model. An imported `tokenizer.json` gives `tok.encode`, `tok.decode` and `tok.count`, traced and replayed the same way, so a prompt's token count is known before a call. A `.gguf` language model is a model prompts route to, with its tokenizer and chat template read from the file and a prompt too long for its context refused when the program is checked.

```corvid-fragment
import model "models/scorer.onnx" hash:sha256:"9f2c…" as scorer effects: local_inference

agent score(values: List<Float>) -> List<Float>:
    features = Tensor.float32(values, [1, 8])
    return scorer(features).to_list()
```

Spec: [local models](./local-models.md)
Tour: `corvid tour --topic local-models`
Roadmap: Native model inference in [backend-ai-roadmap.md](../backend-ai-roadmap.md)
Proof: [driver tests](../../crates/corvid-driver/tests/model_imports.rs) + [tokenizer driver tests](../../crates/corvid-driver/tests/tokenizer_imports.rs) + [runtime tests](../../crates/corvid-runtime/tests/model_calls.rs) + [tokenizer runtime tests](../../crates/corvid-runtime/tests/tokenizer_calls.rs) + [language model driver tests](../../crates/corvid-driver/tests/language_model_imports.rs) + [GGUF tests](../../crates/corvid-models/tests/gguf_generation.rs) + [model tests](../../crates/corvid-models/tests/onnx_models.rs)
Non-scope: Two files giving a language model one name, native and WebAssembly calls, and model outputs whose names are not Corvid names are refused by name for now; no model is bundled or downloaded.

#### Malformed Output Cannot Happen

A typed prompt routed to a local model can only answer a value of its type. At every step the model may only choose tokens that keep the answer a valid start of the type's JSON, and the answer ends when the value is complete, so it parses and fits every time, with no repair attempt. The constraint is the reply schema hosted providers are sent, built once from the declared type. A type it cannot hold exactly is refused when the program is checked, never run unconstrained.

```corvid-fragment
import model "models/qwen2.5-0.5b-instruct-q4_k_m.gguf" as local_chat effects: local_inference

choice Tone:
    Warm
    Neutral
    Harsh

type Review:
    summary: String
    stars: Int
    tone: Tone

prompt judge(text: String) -> Review:
    route:
        _ -> local_chat
    "Judge this review: {text}"
```

Spec: [local language models](./local-models.md#answering-prompts-with-a-local-language-model), [design](../proposals/constrained-generation.md)
Tour: `corvid tour --topic constrained-generation`
Roadmap: Generation constrained to declared types in [backend-ai-roadmap.md](../backend-ai-roadmap.md)
Proof: [typed local prompts](../../crates/corvid-driver/tests/language_model_imports.rs) + [every kind of type](../../crates/corvid-driver/tests/output_constraints.rs) + [random-weight generation](../../crates/corvid-models/tests/gguf_constrained.rs) + [the constraint](../../crates/corvid-models/src/constraint.rs)
Non-scope: local models only, as hosted providers keep their own structured-output modes; typed streams and refinement ranges and lengths are not constrained, and refinements are checked when decoded.

#### Embeddings That Know Their Model

An embedding only means something beside embeddings from the same model, so its type names the model: `Embedding<text_small>`. Two models can both give 1,536 numbers that mean different things, and in other languages a vector store holds plain `float[]` with the model a string in a config file, so searching one model's index with another's query returns wrong results and no error. In Corvid that search is a compile error naming both models, and vectors another model stored are refused by name, never ranked as if comparable.

- **The model is pinned in source.** `provider:`, `name:` and `embeds: <dimension>` say exactly which model made a vector; each answer is checked against the dimension. `model.embed(text)` is a model call: traced, replayed from its trace, and charged to `@budget` by the model's declared `effects:` (a model with none is refused, so a call's cost is never assumed to be nothing).
- **A table stores and searches them.** An `Embedding<m>` column stores each vector with the model's identity. `Table.nearest(r -> r.column, query)` ranks by cosine similarity inside the database, composing with `.where` and `.take`, so only the best rows are read.
- **Each result says how close it is.** A search returns `Ranked<Row>`, the row as `item` and its `score`. It has one `{item, score}` shape in every client, and the row's vector is never sent to a page. Only a search makes a score: there is no constructor, and a prompt cannot claim one.
- **On PostgreSQL** the column is pgvector's `vector(N)` with its model recorded on the column, and `searched approximately` builds an HNSW index. It is written in source because it can return different rows at the margin.
- **Or no provider at all.** `import model "models/all-MiniLM-L6-v2" as minilm` makes `Embedding<minilm>` from a sentence-transformers folder, in-process and offline, its length read from the folder and its identity the folder's files; with the local reranker a program embeds, searches and reranks with nothing leaving the machine.
- **A table of retrieved knowledge says so.** `table Chunk grounded:` makes every row read from it grounded, with the row as its source: a `nearest` result is `Grounded<Ranked<Chunk>>`, and a `where`, `all` or `get` read is `Grounded<Chunk>`. A field of a grounded row keeps the row's sources. So a prompt can be required to cite what was found by meaning or by keyword (`cites found strictly`), and its answer carries the rows it came from.
- **`text.chunks(size)`** splits a document into overlapping pieces to embed.

```corvid
effect embedding_call:
    cost: $0.00002

model text_small:
    provider: openai
    name: "text-embedding-3-small"
    embeds: 1536
    effects: embedding_call

database notes:
    engine: sqlite
    location: env("NOTES_DATABASE")

table Passage:
    key id: String
    text: String
    meaning: Embedding<text_small>

agent added(result: Result<Passage, Conflict<Passage>>) -> Int:
    return match result:
        Ok(saved) -> 1
        Err(conflict) -> 0

agent remember(document: String, text: String) -> Int:
    stored = 0
    for chunk in text.chunks(800):
        passage = Passage(document + "@" + chunk.start.to_string(), chunk.text, text_small.embed(chunk.text))
        stored = stored + added(Passage.insert(passage))
    return stored

agent closest(question: String) -> List<Ranked<Passage>>:
    found = Passage.nearest(p -> p.meaning, text_small.embed(question)).take(5)
    return found.filter(r -> r.score >= 0.5)
```

Spec: [search by meaning](./tables.md#search-by-meaning) and [the design](../proposals/embedding-types.md)
Tour: `corvid tour --topic embeddings`
Roadmap: [Embedding types with model identity](../proposals/embedding-types.md)
Proof: [local_embeddings](../../crates/corvid-driver/tests/local_embeddings.rs) + [tables_grounded](../../crates/corvid-driver/tests/tables_grounded.rs) + [embedding_types](../../crates/corvid-driver/tests/embedding_types.rs) + [embedding_calls](../../crates/corvid-driver/tests/embedding_calls.rs) + [tables_embedding_columns](../../crates/corvid-driver/tests/tables_embedding_columns.rs) + [tables_nearest](../../crates/corvid-driver/tests/tables_nearest.rs) + [ranked_type](../../crates/corvid-driver/tests/ranked_type.rs) + [text_chunks](../../crates/corvid-driver/tests/text_chunks.rs)
Non-scope: The interpreter only, for now: native builds refuse embedding tables and `Ranked` by name (`TextChunk` and `chunks` run natively since 2026-12-03). A live view of a search is refused until its design is reviewed. No model is bundled or downloaded.

#### Transcripts That Cannot Give Orders

Speech becomes text inside the program, with no Python, no network and no key. A hosted model gives the same transcript: declare `model scribe:` with `transcribes: true`, and `scribe.transcribe(audio)` is the same `Stream<Segment>`, so switching changes the declaration, not the loop. `listen.transcribe(audio)` streams each `Segment` as its window is decoded. A segment's words are `Tainted`: what someone said cannot steer a prompt, a tool or an action until the source writes `trusted(segment.text)`. Each transcript is traced by the audio's hash, never the audio, and replays without the model, and the contract lists `Segment`, so every client and an assistant see one shape.

```corvid-fragment
import model "models/whisper-base" as listen effects: local_inference

type VoiceNote:
    audio: Upload<Audio>

agent notes_from(note: VoiceNote) -> List<String>:
    said: List<String> = []
    for segment in listen.transcribe(note.audio):
        said.append(trusted(segment.text))
    return said
```

Spec: [transcribing speech](./local-models.md#transcribing-speech), [design](../proposals/native-model-inference.md#n4-in-detail-speech-to-text-with-whisper)
Tour: `corvid tour --topic speech-to-text`
Roadmap: Native model inference in [backend-ai-roadmap.md](../backend-ai-roadmap.md)
Proof: [speech imports](../../crates/corvid-driver/tests/speech_model_imports.rs) + [transcription](../../crates/corvid-models/tests/whisper_transcription.rs) + [audio decoding](../../crates/corvid-models/tests/whisper_audio.rs) + [Whisper folders](../../crates/corvid-models/tests/whisper_folders.rs)
Non-scope: translation, word-level timestamps and live microphone input are later steps; decoding is greedy, without Whisper's temperature fallback; native and WebAssembly code refuse it.

#### Fan Out Within a Written Limit

An AI app usually runs one step over a list known only at run time: summarize every uploaded document, score every lead. `Promise.all` and `asyncio.gather` start every call at once, with no limit, no budget and no record of order, so 5,000 items become 5,000 simultaneous model calls. Corvid writes the limit where the work is:

<!-- corvid-context score
agent score(lead: String) -> Int:
    return lead.length()
-->

```corvid in score
agent score_all(leads: List<String>) -> List<Int>:
    return parallel for lead in leads, at most 8:
        score(lead)
```

- **At most N, always written.** At most eight items run at once. `at most` is required, from 1 to 256, because how hard to hit a provider and how fast to spend is a choice.
- **Input order.** The results come back as a `List` in the input's order, whatever order they finished in.
- **One record.** Lineage shows the fan-out as one `parallel for lead` span with a branch per item, in input order, each holding that item's steps. An item a failure stopped is marked cancelled.
- **One failure rule.** The first failure in input order is the fan-out's. No item starts after it, and running items stop at their next tool call unless they are past a step that cannot be undone.
- **Budgets checked before running.** Under `@budget`, the worst case is the most items times one item's, checked when the program is checked. So a budgeted agent fans out over a list literal, a bounded `range` or a query ending in `.take(N)`, never over a list of unknown length.
- **Exact replay.** Each item's calls are recorded in input order, and a replay serves item 3 its own answers.

The body is one expression, so items running at once share no local they could assign; an item's steps go in an agent.

Spec: [dynamic fan-out](../proposals/dynamic-fan-out.md), [grammar](./grammar.md)
Tour: `corvid tour --topic dynamic-fan-out`

Runs on the interpreter and in a native binary alike. Non-scope: WebAssembly builds refuse it by name.

#### Overnight AI Work, Paid For Once

Classifying ten thousand tickets overnight should cost half as much as doing it live, and never twice. Provider batch APIs offer the price, but using one means building a queue, a poller, a status table and retry logic, and a job that crashes after submitting either loses the batch or pays for it again. In Corvid it is one word on the prompt:

```corvid
model fast:
    provider: openai
    name: "gpt-4o-mini"
    input_cost_per_million: $0.15
    output_cost_per_million: $0.60
    batch_input_cost_per_million: $0.075
    batch_output_cost_per_million: $0.30

tool save_category(ticket: String, category: String) -> Bool

prompt classify(ticket: String) -> String:
    route:
        _ -> fast
    with batch
    "Classify this support ticket in one word: {ticket}"

agent sort_overnight(tickets: List<String>) -> Int:
    sorted = 0
    for ticket in tickets:
        saved = save_category(ticket, classify(ticket))
        sorted = sorted + 1
    return sorted
```

- **Waiting costs nothing.** The prompt runs in a durable job. The job submits and waits without holding a worker, and checks the batch after 1, 2 and 4 minutes, then every 10.
- **Nothing runs twice.** Every model and tool call in a durable job is journaled: a prompt, a tool, an embedding, speech, an image, a transcript, a reranking, a local model file's run. A job that runs again, after a wait, a failure or an approval, is served each recorded result instead of calling again, streamed answers included.
- **A batch is never paid for twice.** The intent is recorded before anything is sent. A job that stopped after submitting finds its batch by its custom id, on OpenAI by the batch's metadata. On Anthropic, whose batches cannot be searched that way, it is refused by name, naming the request to look for. A submission the provider clearly refused is simply sent again.
- **The batch price, everywhere.** `batch_input_cost_per_million` and `batch_output_cost_per_million` price the call for `@budget`, the usage record and the contract's published cost bound. Without them, the ordinary price, which can only over-count.
- **Refused, never degraded.** Outside a durable job, to a provider with no batch API, or on a prompt that streams (`E0260`), the prompt is refused by name. It is never sent as an ordinary call at the ordinary price.
- **Compiled code waits too.** A compiled program runs inside a durable job (`corvid build --target=jobs`, or any native binary started with `CORVID_JOB_QUEUE` and `CORVID_JOB_ID`). It journals in the same rows, so a job can move between tiers without paying twice. A run that waits for its batch exits 75 and records when to look again.
- **A receipt across the tiers.** An action that can reach a batch prompt is marked `durable` in the contract. `corvid serve` answers it with a run receipt and keeps the run on disk. It runs the action as the person who started it, checking their access before every run, and streams `queued`, `waiting` (with the provider's counts and the next check) and the result, whose expiry the program declares (`runs kept: 168 hours`), as it declares how many runs work at once (`runs at once: 4`). An assistant gets the same receipt through its grant.

Spec: [batch requests](../book/11-prompts.md#batch-requests), [the job journal](../book/10-agents.md), [durable action runs](../proposals/durable-action-runs.md)
Tour: `corvid tour --topic batch-requests`
Roadmap: [batch requests](../proposals/batch-requests.md)
Proof: [batch_prompts](../../crates/corvid-driver/tests/batch_prompts.rs) + [openai_batch](../../crates/corvid-driver/tests/openai_batch.rs) + [anthropic_batch](../../crates/corvid-driver/tests/anthropic_batch.rs) + [job_journal](../../crates/corvid-driver/tests/job_journal.rs) + [a_retried_job_repeats_no_paid_call](../../crates/corvid-driver/tests/a_retried_job_repeats_no_paid_call.rs) + [contract_cost](../../crates/corvid-driver/tests/contract_cost.rs) + [serve_durable_runs](../../crates/corvid-cli/tests/serve_durable_runs.rs) + [native_durable_jobs](../../crates/corvid-driver/tests/native_durable_jobs.rs) + [native_job_runner](../../crates/corvid-driver/tests/native_job_runner.rs)
Non-scope: the interpreter only, as native and WebAssembly builds refuse a batch prompt by name; grouping calls into one provider batch, and Gemini's batch mode are later steps; how many durable runs work at once is one count for the program (`runs at once:`), with a count per action proposed.

#### Every Kind of Model, One Declaration

An application that writes, speaks, draws and ranks usually wires four SDKs with four ways to count cost, retry and log. In Corvid each is a `model` with a provider and a price, and every call is typed, costed, traced and replayed the same way:

```corvid
effect speech_call:
    cost: $0.015

effect image_call:
    cost: $0.04

model narrator:
    provider: openai
    name: "gpt-4o-mini-tts"
    speaks: mp3
    voice: "alloy"
    effects: speech_call

model painter:
    provider: openai
    name: "gpt-image-1"
    draws: png
    size: "1024x1024"
    quality: low
    effects: image_call

model writer:
    provider: anthropic
    name: "claude-haiku-4-5"
    input_cost_per_million: $1.00
    output_cost_per_million: $5.00
    cache_read_cost_per_million: $0.10
    cache_write_cost_per_million: $1.25

type Illustrated:
    caption: String
    picture: Bytes
    narration: Bytes

prompt caption(idea: String) -> String:
    route:
        _ -> writer
    with provider_cache
    system: "You write one-line captions in the house style: plain words, no exclamation marks."
    user: "Caption this: {idea}"

@budget($0.10)
agent illustrate(idea: String) -> Illustrated:
    line = caption(idea)
    return Illustrated(line, painter.draw(idea), narrator.speak(line))
```

- **The format and voice are declared.** `speaks:` and `voice:`, `draws:`, `size:` and `quality:` are the source's, never the provider's defaults, and each answer is checked against them before the program sees it: audio in another format, or a link instead of an image, fails the call by name.
- **Cached prompts priced honestly.** `with provider_cache` lets Anthropic keep the prompt's fixed text; cache reads and writes are priced on their own, and a cached prompt to a model without a write price is refused (`E0254`), so a budget never under-counts.
- **One budget across every kind.** `@budget($0.10)` adds the worst case of the caption, the picture and the narration at compile time.
- **Replay without a provider.** The trace keeps each answer's hash and media type, and a replay gives back the recorded audio and image, in a native build too.
- **Rankings and transcripts too.** `ranker.rerank(question, found, c -> c.text)` ranks search results with a local cross-encoder, keeping their sources, and a hosted transcription answers the same `Stream<Segment>` as a local Whisper model.

Spec: [speaking](./local-models.md#speaking-with-a-hosted-model), [drawing](./local-models.md#drawing-with-a-hosted-model), [reranking](./local-models.md#reranking-search-results), [provider caching](../proposals/ai-breadth.md)
Tour: `corvid tour --topic every-kind-of-model`
Roadmap: [AI breadth](../proposals/ai-breadth.md)
Proof: [speech_synthesis](../../crates/corvid-driver/tests/speech_synthesis.rs) + [image_generation](../../crates/corvid-driver/tests/image_generation.rs) + [provider_cache](../../crates/corvid-driver/tests/provider_cache.rs) + [hosted_transcription](../../crates/corvid-driver/tests/hosted_transcription.rs) + [reranker_imports](../../crates/corvid-driver/tests/reranker_imports.rs)
Non-scope: hosted rerankers wait on accounts the owner chooses; hosted transcription answers one OpenAI response whole; native builds speak and draw but refuse hosted transcription and reranking by name, and WebAssembly builds refuse all of them.

#### Replay And Receipts

Executions become evidence. Traces, deterministic replay, trace-diff, lineage, and signed receipts make behavior changes reviewable.

That gives AI-native programs an audit trail developers can diff, verify, and bundle.

```corvid
@deterministic
@replayable
agent classify(text: String) -> String:
    return text
```

Spec: [replay](../../docs/internals/effect-spec/14-replay.md) and [bundle format](../../docs/internals/bundle-format.md)
Tour: `corvid tour --topic replay-receipts`
Proof: [bundle verification tests](../../crates/corvid-cli/tests/bundle_verify.rs)
Non-scope: Receipts are evidence of observed behavior, not full formal verification of every possible run.

#### Effect-Audited Skills

The only agent skill system where you read a skill's permissions like a nutrition label — and the compiler holds it to them. A skill's `skill.toml` declares its capability ceiling; `corvid add skill` COMPUTES the audit from the source (a dishonest label refuses to install), renders it for consent, and vendors visible, git-diffable code. Every `corvid check`/`corvid run` re-verifies: edit a vendored skill past its label and the next check fails naming the exceeded dimension. DSSE-signed without a registry (one verification proves publisher identity AND content integrity), hash-pinned sources (`local`, `git:`, `github:`), and `corvid skill update` with fresh consent on change.

```sh
corvid add skill github:acme/skills/summarize-repo@v1.2 --publisher-key acme.hex
```

```text
capability label (verified against the source):
  uses:       http, llm
  max trust:  supervisor_required
  max cost:   $0.2500 per call
  reach:      hosts api.github.com (enforced at runtime by [http] allow)
  signed — publisher key `bc7cbcb5636375fa` verified; content hashes match.
```

Guide: [Extending your agent](../../docs/guides/capabilities.md)
Proof: [skill audit + signing + pin tests](../../crates/corvid-driver/src/skills/)
Non-scope: hosted registry (post-v1.0); reach hosts/paths are enforced at runtime by `[http] allow` / `[io] root`, declared on the label.

#### Typed MCP In One Command

`corvid add mcp <name> --cmd ...|--url ...` discovers the server's tools and generates a typed module — one typed agent per tool from the server's own JSON schemas, each tool's arguments a record written as JSON with `to_json()`, so escaping is never string concatenation and the module runs on the interpreter and in a built program. Untrusted servers stay approval-gated through the generated wrappers; `corvid mcp regen` refreshes the module when the server changes. `corvid add connector <provider>` does the same for the shipped connectors, rendering each manifest into scope effects + operation tools with `dangerous` on quarantined writes.

Guide: [Extending your agent](../../docs/guides/capabilities.md)
Proof: [MCP codegen tests](../../crates/corvid-driver/src/mcp_codegen.rs) + [connector scaffold tests](../../crates/corvid-cli/src/commands/connector_scaffold.rs)
Non-scope: nested schema shapes fall back to one `args_json` parameter, stated in the generated comment.

#### Prompt Injection Is a Compile Error

OWASP's #1 LLM risk, caught by the type system instead of runtime hope. An effect declared `data: untrusted` marks its results — retrieved documents, user messages, untrusted MCP output — as `Tainted<T>`. Taint is contagious: concatenation preserves it, and a prompt that reads tainted content produces tainted output (the LLM read attacker-controlled text). `Tainted<T>` is never assignable to `T`, and passing it to an approval-requiring call (a `dangerous` tool, or one at supervisor/human trust) is a **compile error**.

```corvid-error E0115
effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content

effect llm_call:
    cost: $0.01

prompt extract_recipient(page: String) -> String uses llm_call:
    "Who should be paid, according to {page}?"

effect send_money:
    trust: human_required
    reversible: false

tool pay(recipient: String, amount: Float) -> String dangerous uses send_money

agent assistant(url: String) -> String:
    page = fetch_page(url)
    recipient = extract_recipient(page)   # tainted: the model read the page
    approve Pay(recipient, 100.0)
    return pay(recipient, 100.0)          # error: untrusted content
                                          # cannot parameterize pay
```

The only way through is the explicit, greppable `trusted(expr)` boundary — one reviewable place a human asserts the value was constrained. It is `Grounded<T>`'s provenance machinery inverted: instead of tracking where trusted data came from, it tracks where untrusted data must not go.

Spec: [injection-taint design](../../docs/meta/50i-injection-taint-design.md)
Tour: `corvid tour --topic injection-taint`
Guarantee: `taint.untrusted_cannot_reach_dangerous` (Static)

#### Replay-Safe Secret Access

`secret_read` solves the secrets-in-traces problem instead of ignoring it: the program receives the real value, the recorded trace event carries a redacted copy (`<redacted:XY>` + `value_redacted: true` — a RuntimeChecked guarantee, `secrets.trace_never_carries_value`), and Substitute-mode replay re-reads the live environment instead of substituting, so a rotated credential diverges honestly instead of replaying a value the trace never stored. A missing secret is `Ok` with `present: false`.

```corvid
import "std:secrets" use secret_read

agent api_key() -> Result<String, String>:
    key = secret_read("ANTHROPIC_API_KEY")?
    if not key.present:
        return Err("set ANTHROPIC_API_KEY")
    return Ok(key.value)
```

Spec: [`std.secrets` reference](../../docs/reference/stdlib/secrets.md)
Tour: `corvid tour --topic replay-safe-secrets`
Proof: [secrets + cache e2e tests](../../crates/corvid-driver/tests/executing_secrets_cache_through_driver.rs)
Non-scope: `secret_read` returns the text as a `String`, so forwarding it into another tool's arguments records it in that tool's events; [`Secret`](#secrets-that-never-reach-a-trace-a-prompt-or-a-log), read with `secret(name)`, closes that channel.

#### Provenance-Keyed Cache

`cache_put` / `cache_get` / `cache_invalidate` / `cache_invalidate_provenance` — an in-run cache whose eviction composes with provenance: entries carry the provenance key of the source they were derived from, and one call drops everything computed from a changed source, across namespaces. Misses are modeled `Ok` states (`hit: false`); all four tools record and replay-substitute as ordinary tool events, so replayed runs see identical cache behavior.

Spec: [`std.cache` reference](../../docs/reference/stdlib/cache.md)
Tour: `corvid tour --topic provenance-cache`
Proof: [secrets + cache e2e tests](../../crates/corvid-driver/tests/executing_secrets_cache_through_driver.rs)
Non-scope: in-memory, per-run scope; String values in v1.

#### Governed Cron

Language-level `schedule "<cron>" zone "<tz>" -> agent(args)` declarations execute under the scheduler runner: `corvid schedule run --source app.cor` registers each declaration as a durable schedule manifest and fires due jobs through the durable-jobs worker pool. Scheduled agents inherit the whole durable story — per-job tracing (JSONL traces for `@replayable` agents), retries with backoff, dead-letters, idempotent fires, DST-aware timezone handling, and missed-fire recovery policies — because scheduling rides the same queue everything else does, instead of a side mechanism with weaker guarantees.

Guide: [Jobs and schedules](../../docs/guides/jobs.md)
Proof: [scheduler runner e2e tests](../../crates/corvid-cli/tests/schedule_run.rs)
Non-scope: schedule arguments are literals (the manifest is a durable artifact); computation belongs in the target agent.

#### Replay Quarantine For Durable Jobs

`@replayable` durable jobs record a typed JSONL trace on their first run. `corvid jobs replay --source <path>.cor --job <id>` reproduces the run from the trace, and during replay every side-effect surface refuses to escape: LLM adapter calls, outbound HTTP, application store writes, and filesystem writes. Recorded calls substitute from the trace; unrecorded ones fail closed with a typed `QuarantineViolation` naming the surface.

This makes "replay didn't leak" a runtime invariant instead of a property of the test harness.

```corvid
@replayable
agent daily_brief(user_id: String) -> String:
    return "brief for " + user_id
```

```bash
corvid jobs run --source app.cor --state queue.db --workers 1 --max-runtime-ms 0
corvid jobs replay --source app.cor --job <job_id>
```

Spec: [phase-38 replay-quarantine design](../../docs/phases/phase-38-replay-quarantine.md)
Tour: `corvid tour --topic replay-quarantine`
Proof: [replay quarantine corpus](../../crates/corvid-runtime/tests/replay_quarantine_corpus.rs)
Non-scope: Quarantine ensures no real side effect escapes a Substitute-mode replay; it does not verify the original recording was correct, and it does not cover surfaces the runtime does not own (e.g. raw process spawns outside `IoRuntime`).

### Adaptive Routing

#### Typed Model Routing

Models are declarations with capabilities and policy dimensions. Prompt dispatch is checked against those contracts.

Instead of stringly selecting models in application code, routing becomes part of the typed program.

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

Spec: [typed model substrate](../../docs/internals/effect-spec/13-model-substrate-shipped.md)
Tour: `corvid tour --topic model-routing`
Proof: [dispatch tests](../../crates/corvid-vm/src/tests/dispatch.rs)
Non-scope: Routing declarations do not automatically benchmark model quality.

#### Progressive Refinement

A prompt can try cheap models first and escalate only when confidence falls below a typed threshold.

That makes cost-quality tradeoffs explicit and reviewable rather than hidden in orchestration glue.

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

Spec: [progressive refinement](../../docs/internals/effect-spec/13-model-substrate-shipped.md#135-progressive-refinement-slice-e)
Tour: `corvid tour --topic progressive-routing`
Proof: [progressive dispatch tests](../../crates/corvid-vm/src/tests/dispatch.rs)
Non-scope: Thresholds depend on calibrated adapter confidence.

#### Ensemble Voting

One prompt can dispatch to several models concurrently and fold answers through a typed voting strategy.

The strategy is source-level, so reviewers can see when consensus is required instead of guessing from runtime code.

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

Spec: [ensemble voting](../../docs/internals/effect-spec/13-model-substrate-shipped.md#137-ensemble-voting-slice-f)
Tour: `corvid tour --topic ensemble-voting`
Proof: [ensemble tests](../../crates/corvid-vm/src/tests/dispatch.rs)
Non-scope: Majority voting is shipped; arbitrary custom vote functions require future function-value work.

#### Jurisdiction And Privacy Routing

Model declarations can carry regulatory dimensions such as jurisdiction, compliance, and privacy tier.

That lets the compiler enforce declared routing constraints before data crosses a boundary.

```corvid
model eu_private:
    jurisdiction: eu_hosted
    compliance: gdpr
    privacy_tier: strict
    capability: expert
```

Spec: [regulatory dimensions](../../docs/internals/effect-spec/13-model-substrate-shipped.md#134-regulatory--compliance--privacy-dimensions-slice-d)
Tour: `corvid tour --topic privacy-routing`
Proof: [dimension law tests](../../crates/corvid-types/src/effects.rs)
Non-scope: The compiler enforces declared facts; legal compliance still requires operations, contracts, and audits.

### Streaming

#### Streaming Effects

Streams are typed values that carry effects while data is still arriving. Budgets, confidence, provenance, and backpressure are not after-the-fact logs.

This makes streaming AI workflows safer without forcing users into untyped callback systems.

```corvid
agent count() -> Stream<Int>:
    yield 1
    yield 2
```

Spec: [streaming](../../docs/internals/effect-spec/08-streaming.md)
Tour: `corvid tour --topic streaming-effects`
Proof: [stream tests](../../crates/corvid-vm/src/tests/stream.rs)
Non-scope: Provider token streaming runs today. A plain `-> Stream<String>` prompt streams deltas from every provider adapter, and from local models, through this algebra: mid-stream token limits, confidence floors and budget termination. The trace records chunk boundaries, so replay re-chunks identically. A typed `Stream<T>` yields each item as it is written ([Typed Items As The Model Writes Them](#typed-items-as-the-model-writes-them)). A prompt with a multi-model dispatch clause (route, progressive, rollout, ensemble, adversarial) makes one whole call. Provider-native continuation depends on provider APIs.

#### Typed Items As The Model Writes Them

A prompt returning `Stream<Issue>` yields every issue the model lists, each one as soon as its text is complete, and each checked as an `Issue`.

Other stacks parse half-written JSON by hand or wait for the whole answer. In Corvid, one reader serves OpenAI, Anthropic, Gemini, Ollama and local models, and a replay yields the same items at the same points.

```corvid
type Issue:
    line: Int
    message: String

prompt review(code: String) -> Stream<Issue>:
    "List the problems in this code, one issue per problem: {code}"
```

Spec: [prompts](../book/11-prompts.md#a-stream-of-typed-items)
Tour: `corvid tour --topic typed-item-streams`
Roadmap: [typed prompt streams](../proposals/typed-prompt-streams.md)
Proof: [interpreter stream tests](../../crates/corvid-vm/src/tests/stream.rs), [hosted providers](../../crates/corvid-driver/tests/hosted_typed_streams.rs), [local models](../../crates/corvid-driver/tests/language_model_imports.rs)
Non-scope: the interpreter only. A prompt that must be judged whole (repair, strict citations, a judge, calibration, a dispatch clause, anything grounded) yields its items when the answer ends. `Stream<List<T>>` yields whole lists.

#### Progressive Structured Streams

`Partial<T>` lets a program read complete fields as they arrive while the rest of a structured response is still forming.

The type system exposes incomplete state safely instead of asking users to parse half-valid JSON.

```corvid
type Plan:
    title: String
    body: String

agent read(snapshot: Partial<Plan>) -> Option<String>:
    return snapshot.title
```

Spec: [streaming](../../docs/internals/effect-spec/08-streaming.md)
Tour: `corvid tour --topic partial-streams`
Proof: [partial stream tests](../../crates/corvid-types/src/tests.rs)
Non-scope: Full native parity for every partial-stream path remains backend work. A `Partial<T>` from a model prompt is read from the model's whole reply, so its fields arrive together rather than one by one; a typed `Stream<T>` yields each item as it is written (see the Streaming Effects non-scope above).

#### Typed Stream Resumption

`ResumeToken<T>` captures the typed stream element contract so continuation cannot resume the wrong prompt shape.

This gives interrupted streams a language-level recovery boundary instead of an ad hoc provider session string.

<!-- corvid-context draft
prompt draft(topic: String) -> Stream<String>:
    "Write about {topic}"
-->

```corvid in draft
agent capture(topic: String) -> ResumeToken<String>:
    stream = draft(topic)
    return resume_token(stream)
```

Spec: [streaming](../../docs/internals/effect-spec/08-streaming.md)
Tour: `corvid tour --topic stream-resume`
Proof: [stream resume tests](../../crates/corvid-vm/src/tests/stream.rs)
Resuming reopens the prompt with the chunks already delivered as context. Continuing the original session depends on support from the provider.

#### Declarative Fan-Out / Fan-In

Streams can split by structured fields and merge back with deterministic ordering.

The stream topology is visible in the program, so effects and ordering can be preserved through orchestration.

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

Spec: [streaming](../../docs/internals/effect-spec/08-streaming.md)
Tour: `corvid tour --topic stream-fanout`
Proof: [stream type tests](../../crates/corvid-types/src/tests.rs), [both engines alike](../../crates/corvid-codegen-cl/tests/parity/stream_fan_out.rs)
Non-scope: Field-keyed split is shipped; first-class lambda extractors wait for function values.

### Verification

#### Proof-Carrying Dimension Registry

Corvid can distribute pieces of the effect algebra as signed artifacts with law checks, proofs, and regression programs.

This is how the language can grow new policy dimensions without turning the compiler into a trust bottleneck.

```corvid
effect local_policy:
    data: pii
    reversible: true

tool read_profile(id: String) -> String uses local_policy
```

Spec: [dimension artifacts](../../docs/internals/effect-spec/dimension-artifacts.md)
Tour: `corvid tour --topic effect-registry`
Proof: [dimension registry tests](../../crates/corvid-driver/src/dimension_registry.rs)
Non-scope: The registry distributes declarations, not executable code or unverified trust.

#### Adversarial Bypass Testing

The compiler ships with a bypass-attempt taxonomy so AI can attack Corvid's own effect system in CI.

That turns "AI safety" into a regression target instead of a slogan.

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

Spec: [adversarial taxonomy](../../docs/internals/effect-spec/adversarial-taxonomy.md)
Tour: `corvid tour --topic adversarial-tests`
Proof: [adversarial tests](../../crates/corvid-driver/src/adversarial.rs)
Non-scope: Live LLM generation expands the corpus; deterministic seeds remain the safety gate.

#### Executing File-I/O Surface

Corvid's `std/io` module ships three executing tools — `io_read_text`, `io_write_text`, `io_list_dir` — that flow through typed effect rows (`io_read`, `io_write`, `io_list`) and a runtime-enforced `[io] root` confinement boundary.

The security boundary is **declared in `corvid.toml`** and signable: a signed cdylib carries `io_source.fs_path_confinement` + the two replay-quarantine guarantees in its claim manifest, so a host can verify the binary refuses to operate outside the declared root.

```corvid
import "std:io" use io_read_text, io_write_text

agent persist_summary(date: String, body: String) -> Result<String, String>:
    io_write_text(date + ".txt", body)?
    return Ok(date)
```

All three tools return `Result` — a missing file, an OS error, or a policy refusal is an Err VALUE naming the cause, never a crash. Calls outside the configured `[io] root` return Err with a structured diagnostic naming the offending path AND the root. Calls inside a `@deterministic` agent are rejected at typecheck. Calls during replay either substitute from the recorded trace or diverge — the filesystem is provably untouched.

Spec: [`std.io` reference](../../docs/reference/stdlib/io.md)
Tour: `corvid tour --topic file-io`
Proof: [executing I/O tests](../../crates/corvid-runtime/tests/executing_io_tools.rs) + [replay-quarantine corpus](../../crates/corvid-runtime/tests/replay_quarantine_corpus.rs) + [path-confinement tests](../../crates/corvid-runtime/src/io.rs)
Non-scope: Confines paths to the declared root; does not police what user code does with the contents.

#### Declared HTTP Client

A program calls another service through a `connector`, and every consequential choice about the request is written in source: how long it may take (`timeout: 10s`), which redirects it follows (`redirects: never | same_host | allowed_hosts`), and how its failures are typed (`on failure -> Unreachable`). Omitting the timeout or the redirect policy is a compile error. A `hosts: allowed_hosts` connector takes the URL as a parameter, for pages and callbacks a program learns at run time.

Under every connector sits a **two-layer security boundary**: an always-on structural SSRF block that refuses RFC1918, loopback and link-local hosts regardless of allowlist, and the project's `[http] allow` list, which fails closed when unconfigured. A redirect never carries the credential to another host, and a `POST` is never silently re-sent as a `GET`. A signed cdylib carries `io_source.http_ssrf_structural_block`, `io_source.http_allowlist_enforcement` and `io_source.http_quarantine_on_replay` in its claim manifest.

<!-- corvid-context http-read
effect http_read:
    data: external
-->

```corvid in http-read
choice FetchError:
    Unreachable(reason: String)

connector web:
    hosts: allowed_hosts
    timeout: 10s                          # omit → compile error
    redirects: allowed_hosts              # never | same_host | allowed_hosts
    published: no                         # yes lists it at /.well-known/corvid
    modes: [real, replay]
    operation page(url: String) -> Result<Response<String>, FetchError> uses http_read:
        GET url
        response: text
        on failure -> Unreachable         # refused, timed out, unreachable → a typed value
```

```toml
[http]
allow = ["hooks.example.com"]
```

A URL whose host is not in `[http] allow` is refused with a diagnostic naming the host and the allowlist; a host in a private range is refused before the allowlist is consulted, so even `[http] allow = ["127.0.0.1"]` cannot reach loopback. The trace records every attempt and redirect with header names only, and replay answers from the recording without touching the network. The `http_get` and `http_post_json` tools this entry once described are replaced by connectors.

Spec: [HTTP client proposal](../../docs/proposals/http-client.md) · [connector grammar](../../docs/reference/grammar.md#connector-declarations)
Tour: `corvid tour --topic http-client`
Roadmap: Complete HTTP client in [backend-ai-roadmap.md](../backend-ai-roadmap.md)
Proof: [any-host connectors and `on failure`](../../crates/corvid-driver/tests/connector_any_host.rs) + [redirect, timeout and policy tests](../../crates/corvid-runtime/src/http.rs) + [replay-quarantine corpus](../../crates/corvid-runtime/tests/replay_quarantine_corpus.rs)
Non-scope: Enforces the declared timeout, redirect policy, SSRF block, allowlist and replay quarantine; does not police what the program does with a response, resolve hostnames before the SSRF check, or run on the native target yet.

#### Executing SQLite Surface

Corvid's `std/db` module ships three executing tools — `db_open`, `db_query`, `db_execute` — that flow through typed effect rows (`db_egress_open`, `db_egress_read`, `db_egress_write`) and three **load-bearing structural properties**:

1. **SQL injection is prevented structurally**, not by escaping. The `db_query` / `db_execute` tools' `List<DbParam>` signature forces every value through the typed constructors (`db_param_int`, `db_param_text`, etc.), and the runtime binds via `rusqlite::params_from_iter` over typed `DbValue`s. There is no `format!` call anywhere on the dispatch path; a literal `"'; DROP TABLE users; --"` placed in `db_param_text` survives as text data and never reaches SQLite's parser. The structural argument is pinned by a runtime unit test AND an end-to-end driver test against a real Corvid program.

2. **`[io] root` path confinement reuses the file-I/O boundary.** `db_open` routes through the same `IoToolPolicy` the io tools use; SQLite is structurally as narrow as `io_write_text`. No separate `[db]` allowlist exists. The documented special case `":memory:"` bypasses path resolution.

3. **`DbHandle` is an opaque, refcounted primitive type.** Constructed only by `db_open`'s typed-Value dispatch path; user code cannot forge a handle through JSON round-trip (the VM's `json_to_value` REFUSES to mint a `Type::DbHandle` from any payload, including the trace-debug sentinel shape).

The security boundary is **declared in `corvid.toml`** (via `[io] root`) and signable: a signed cdylib carries `io_source.sqlite_parameter_binding_only`, `io_source.sqlite_write_quarantine_on_replay`, `io_source.sqlite_read_passthrough_on_replay`, and the reused `io_source.fs_path_confinement` in its claim manifest.

```corvid
import "std:db" use db_open, db_execute, db_query, db_param_int, db_param_text

agent record_user(email: String) -> Result<Int, String>:
    handle = db_open(":memory:")?
    db_execute(handle, "CREATE TABLE users(id INTEGER PRIMARY KEY, email TEXT NOT NULL)", [])?
    db_execute(handle, "INSERT INTO users(id, email) VALUES (?, ?)", [db_param_int(1), db_param_text(email)])?
    rows = db_query(handle, "SELECT id FROM users WHERE email = ?", [db_param_text(email)])?
    return Ok(rows[0].rows_affected)
```

All three tools return `Result` — open failures, SQL errors, and confinement refusals are Err VALUES naming the cause.

Calls inside a `@deterministic` agent are rejected at typecheck. Calls during Substitute-mode replay refuse `db_execute` with `QuarantineViolation { surface: "db", .. }` — the database is provably untouched. SQLite only; the Postgres path remains envelope-only (declare a Postgres tool in user code and reach `corvid-runtime::PostgresDbRuntime` from a tool wrapper).

Spec: [`std.db` reference](../../docs/reference/stdlib/db.md)
Tour: `corvid tour --topic sqlite`
Proof: [end-to-end SQLite tests](../../crates/corvid-driver/tests/executing_sqlite_through_driver.rs) + [DbHandleRegistry tests](../../crates/corvid-runtime/src/db.rs) + [replay-quarantine corpus](../../crates/corvid-runtime/tests/replay_quarantine_corpus.rs)
Non-scope: SQLite only — the Postgres path remains envelope-only. Path confinement reuses `[io] root`; no separate `[db]` allowlist exists.

#### Executing JSON Surface (Opaque + Typed)

Corvid handles JSON in TWO complementary shapes — the load-bearing "no Python required for JSON" promise of the batteries umbrella:

1. **Opaque path** — the `std/json` module's 13 executing tools: `json_parse(text) -> Result<JsonValue, String>`, typed accessors (`json_get_int`, `json_get_string`, ...), fluent builder (`json_object_new` → `json_object_set_*` → `json_object_finish`). For dynamic JSON: LLM responses of unknown shape, debug tooling, polymorphic APIs.

2. **Typed decoding** — `User.from_json(text)` decodes into a declared type and returns `Result<User, JsonError>`, where a `JsonError` names the failing field's path, what was expected and what was found. `from_json_strict` also rejects undeclared keys, and `value.to_json()` encodes any value. They use the same public mapping as HTTP routes and the published OpenAPI schemas, need no import, and are pure, so `@deterministic` code may call them. For typed APIs and the HTTP, JSON and SQLite walk-through in [Talking to the outside world](../book/18-talking-to-the-outside-world.md).

The surface enforces two **load-bearing structural safety properties**:

1. **Parse safety** — `json_parse` or `from_json` on arbitrary bytes returns `Result::Err` rather than panicking.
2. **Field-type safety** — `json_get_int` against a String field returns `Result::Err`, never coerces; a shape mismatch in `from_json` is an `Err` naming the field.

The security boundary is **structural in the typechecker**: a signed cdylib carries `json.parse_safety_no_panic` and `json.field_type_safety_at_access_boundary` in its claim manifest. `from_json` refuses at compile time any type containing `Grounded`, because JSON text cannot prove provenance, and `to_json` on tainted data returns `Tainted<String>`.

```corvid
type User:
    id: Int
    email: String

import "std:json" use json_parse, json_get_int

agent opaque(text: String) -> Result<Int, String>:
    parsed = json_parse(text)?
    return json_get_int(parsed, "id")

agent typed(text: String) -> Result<Int, String>:
    user = User.from_json(text).map_err(e -> e.message)?
    return Ok(user.id)
```

The `std/json` tools are rejected inside a `@deterministic` agent at typecheck, like every tool call. JSON parse/build are deterministic and process-internal so replay-mode dispatch runs IDENTICALLY to live (no quarantine flag needed). The cdylib `corvid_json_*` C-ABI exports already exist in `corvid-runtime::ffi_bridge::json_exports`; the native target does not compile `JsonValue` / `JsonBuilder` or the typed methods yet.

Spec: [`std.json` reference](../../docs/reference/stdlib/json.md)
Tour: `corvid tour --topic json`
Roadmap: Typed JSON encode and decode in [backend-ai-roadmap.md](../backend-ai-roadmap.md)
Proof: [end-to-end JSON tests](../../crates/corvid-driver/tests/executing_json_through_driver.rs) + [typed JSON tests](../../crates/corvid-driver/tests/typed_json_e2e.rs) + [runtime JSON tests](../../crates/corvid-runtime/src/json.rs) + [replay-quarantine corpus](../../crates/corvid-runtime/tests/replay_quarantine_corpus.rs)
Non-scope: No JSON Path / JSONata / JMESPath query language (nested access via `json_get_object` chains). Native-target support is a follow-up slice.

#### Governed Retrieval

> **Retired in favour of typed tables.** `rag_ingest`, `rag_search` and `rag_search_keywords` are `@retired`, and each call names its replacement. Every guarantee below now holds for a typed table with an embedding column (see [Embeddings That Know Their Model](#embeddings-that-know-their-model)), with the model in the type and each result's sources kept by a `grounded` table. They are removed one release after this one.

`std/rag`'s `rag_ingest` / `rag_search` are retrieval **with the moat attached** — the part every RAG framework leaves to convention, Corvid enforces:

1. **Path confinement**: index paths resolve through the same `[io] root` policy as file I/O — fails closed when unconfigured, rejects traversal and absolute escapes.
2. **Honest failures**: missing index, bad arguments, embedder errors, and policy rejections are `Result::Err` values, never traps.
3. **Provenance on every chunk**: each retrieved `RagChunkEnvelope` carries its `provenance_key` + `effect_meta` — checkable, threadable values.
4. **Replay substitution**: the calls are traced like every executing tool; on replay the recorded results return and the embedder never fires.
5. **Honest degradation**: with no `[rag]` embedder in corvid.toml, search falls back to term-scored lexical matching over the same index — identical program behavior, lower recall. A declared embedder that cannot run (its key is not set, or its name is not a provider) refuses to start by name instead: retrieval never quietly gets weaker than the configuration asks for.

Embedders (OpenAI / Ollama) configure in `corvid.toml` `[rag]`; ingestion chunks with overlap and embeds in one call.

Spec: [`std.rag` reference](../../docs/reference/stdlib/rag.md)
Tour: `corvid tour --topic governed-retrieval`
Proof: [end-to-end RAG tests](../../crates/corvid-driver/tests/executing_rag_through_driver.rs)
Non-scope: No loaders on the tool surface (PDF/HTML loaders exist runtime-side); no reranking; effect-level `Grounded<T>` wrapping waits for cross-module provenance composition (post-v1.0) — provenance travels explicitly in the envelope values.

#### MCP With Governance

Consume any Model Context Protocol tool server through `mcp_call` — with the moat intact: servers are **untrusted by default** (calls go through the runtime approver before any transport I/O; `trust = "autonomous"` loosens explicitly), every call is traced and **replay-substituted** (replays never contact a server), and every failure including approval denial is an `Err` value. stdio + HTTP transports. Try `corvid tour --topic mcp`.

Proof: [MCP integration tests](../../crates/corvid-runtime/tests/mcp_integration.rs)
Non-scope: client only (MCP server is post-v1.0); no compile-time tool introspection — pair with `std/json` typed accessors.

#### Governed Concurrency

`parallel:` runs named arms concurrently and joins when all complete — with the governance intact: arm costs **sum** into `@budget`, arm traces flush in **arm order** so `corvid replay` reproduces a concurrent run deterministically (zero trace-schema changes), and failures are arm-ordered, not completion-ordered. Try `corvid tour --topic parallel`.

Proof: [parallel tests](../../crates/corvid-vm/src/tests/parallel.rs)
Non-scope: racing/select, cancellation, streaming arms (post-v1.0); each arm is one call — wrap richer logic in an agent.

#### Executing Time & Randomness Surface

Corvid's `std/time` and `std/random` modules make the two most common sources of hidden nondeterminism — clock reads and random draws — **visible to the effect system**. `time_now_utc`, `time_monotonic_ms`, `random_float`, and `random_int` are tools flowing through typed effect rows (`time_wall`, `time_monotonic`, `rand_draw`), which means:

1. **Replay substitutes them.** Tool calls are traced; in Substitute-mode replay the recorded instant / draw is returned instead of touching the live clock or entropy source. A time-dependent agent re-runs deterministically with no seed-management convention.
2. **`@deterministic` rejects them at compile time.** The declaration-kind classifier already rejects tool calls inside `@deterministic` bodies — an agent that secretly reads the clock or rolls dice is a compile error.

The pure math methods (`abs`, `min`, `max`, `pow`, `sqrt`, `floor`, `ceil`, `round`) live on the builtin-method table under the always-checked rule (Int overflow traps; `sqrt` of a negative traps; `floor`/`ceil`/`round` return `Int` and trap on NaN). Durations are plain `Int` milliseconds — checked arithmetic IS the duration API.

```corvid
import "std:time" use time_now_utc, time_format_iso
import "std:random" use random_int

agent schedule_followup(days: Int) -> String:
    now = time_now_utc()
    return time_format_iso(now.epoch_ms + days * 86400000)

agent roll() -> Int:
    return random_int(1, 6)
```

Spec: [`std.time` reference](../../docs/reference/stdlib/time.md) + [`std.random` reference](../../docs/reference/stdlib/random.md)
Tour: `corvid tour --topic deterministic-time`
Proof: [end-to-end time/math/random test](../../crates/corvid-driver/tests/executing_time_through_driver.rs) + [replay substitution test](../../crates/corvid-runtime/tests/replay_quarantine_corpus.rs)
Non-scope: UTC only (no timezone database or calendar arithmetic); no seeded PRNG surface — reproducibility comes from replay.

#### The Agent Graph, Drawn from the Code

`corvid graph` draws each entry point's steps from the compiled program: every tool, prompt, nested agent and `approve`, the paths of each branch and each loop's bound, with each step's worst-case cost and source line. Dangerous tools are marked, and tools and prompts no entry point reaches are listed.

It is the tree `@budget` checks, not a graph built by hand beside the code, so it cannot drift from what the code does. `--format mermaid` writes a flowchart for a pull request, and `--format json` is the typed document an assistant reads.

```console
$ corvid graph refund.cor --agent refund_bot
agent refund_bot                                 worst case $0.030
├─ tool lookup_order                             free                     refund.cor:22
├─ approve IssueRefund                           a person decides         refund.cor:23
├─ one of these paths                            $0.020                   refund.cor:25
│  ├─ path 1
│  │  └─ prompt escalate                         $0.020                   refund.cor:26
│  └─ path 2
│     └─ tool issue_refund (dangerous)           $0.010                   refund.cor:28
└─ loop, at most 50 times                        $0.010                   refund.cor:29
   └─ tool notify                                $0.0002                  refund.cor:30
```

Spec: [agent graph reference](./agent-graph.md)
Tour: `corvid tour --topic agent-graph`
Roadmap: The agent graph drawn from the code in [backend-ai-roadmap.md](../backend-ai-roadmap.md)
Proof: [driver tests](../../crates/corvid-driver/tests/agent_graph.rs) + [command tests](../../crates/corvid-cli/tests/graph_cmd.rs)
Non-scope: a run's actual path (`corvid trace lineage`); an imported module's own entry points.

#### Ask the Compiler, Not the Text

A coding assistant learning a Python or TypeScript app searches text and guesses who calls what; it misses the screen that posts to an endpoint, or the assistant tool built from it. `corvid mcp serve` gives the assistant the compiler instead. It is a read-only Model Context Protocol server over stdio, and it answers from the same code paths the build uses:
- `check`: diagnostics with codes and positions;
- `explain`: what an error code means;
- `actions`: every action, from the Application Contract;
- `callers_of`: every use of an action, agent, prompt, tool or function, in every tier and module, a test file's `mock` of a tool or prompt included;
- `effects_of`: what an agent or action can do and cost: its effects, each approval and the dangerous tool it guards, each dangerous call, and its worst-case cost with its `@budget`;
- `impact_of_change`: what the uncommitted changes do, against the last commit: each declaration changed, added or removed, every use of each, and each action change a client of the published contract would see, breaking ones first.

```console
$ corvid mcp serve        # an assistant calls tools/call callers_of {"name": "move_card"}
form                agent board_controls       src/main.cor:27
call                test moves_a_card          src/main.cor:41
call                agent sweep                src/report.cor:6
assistant_exposure  action move_card           src/main.cor:19
```

`callers_of` reads the resolver's bindings, the ones go-to-definition uses, for every module the module graph loads, so a caller in another file is found through its `use` or `alias.name` import. `impact_of_change` compares each declaration's written text with the last commit's and finds the uses with the same index, so it answers even when the change stops the program compiling. Then the contract diff is skipped, and the answer says why. The server never writes a file, runs a program or calls a model.

Spec: [compiler questions for coding AIs](../proposals/compiler-questions-for-coding-ais.md)
Tour: `corvid tour --topic compiler-questions`
Roadmap: Compiler questions for coding AIs in [backend-ai-roadmap.md](../backend-ai-roadmap.md)
Proof: [driver tests](../../crates/corvid-driver/tests/callers.rs) + [MCP session tests](../../crates/corvid-cli/tests/compiler_mcp.rs)
Non-scope: what a change to the working tree breaks (`impact_of_change`, next) and an effect and cost summary (`effects_of`); writing code.

#### Calcs the Compiler Runs

A `calc` is a function that only computes. It may call other calcs and pure builtins; a tool, a prompt, an agent, an `approve` or an `ask` inside one is a compile error. Most languages cannot promise that of a function. Corvid can, and builds on it: what only computes can be run by the compiler, and can be a rule that holds in every tier.

**The compiler runs it.** An expression made only of constants and calls to calcs is evaluated while compiling, by the interpreter that would run it. One that can never succeed is a compile error at the expression:

```console
$ corvid check src/main.cor
[E0269] `share(100, 0)` can never succeed: division by zero
    it stops at line 5: `return total / people`
```

Nothing is written to ask for this. The limits are counted steps, never time, so every machine gives the same answer; a calc that takes too long is left for run time with a note (`W0213`), and the compiler neither hangs nor crashes on one that loops or recurses for ever.

**It can be a field's rule.** A calc that takes a value and returns `Bool` refines a field, with what a person should be told:

```corvid
calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
```

Every `Order` built in code has a valid `sku`; a refused value stops the run with the field, the message and the value, and a constant that breaks the rule is a compile error. The rule is an ordinary calc, tested with `test` and callable from code.

The rule also holds on what a route or an action receives, however it is called, by an assistant included: a refused value is `400` naming the field, the rule and the message.

A rule is never skipped. A built program runs it where a value is built or a field assigned, with the interpreter's sentence and the same budget, counted in rounds on both. A tier that cannot run a calc rule yet refuses by name: a built program that decodes a type with a rule, a parameter, the browser. They are being built in the slices of the proposal below.

Spec: [pure functions as a headline feature](../proposals/pure-functions-as-a-headline.md), [calcs evaluated at compile time](../proposals/calcs-at-compile-time.md), [a calc as a refinement](../proposals/calc-refinements.md)
Tour: `corvid tour --topic calc`
Roadmap: the phases in [pure functions as a headline feature](../proposals/pure-functions-as-a-headline.md)
Proof: [compile-time evaluation tests](../../crates/corvid-driver/tests/calcs_at_compile_time.rs) + [calc rule tests](../../crates/corvid-driver/tests/calc_refinements.rs) + [both engines](../../crates/corvid-driver/tests/calc_rules_native.rs) + [step budget tests](../../crates/corvid-vm/src/tests/constant_eval.rs)
Non-scope: a calc rule on a value native code decodes, on parameters and in the browser (refused by name until built); following names bound to constants; writing the computed value into the program.

### The Application Surface

#### Define Once, Get Everything

A Corvid backend describes its whole public interface as a machine-readable Application Contract. From that one artifact the compiler emits a standard OpenAPI 3.1 document, an AI-native `corvid-ai.json` (streaming events, grounding, approvals, confidence, cost, latency — the behavior OpenAPI cannot express), a universal `corvid dev` console, and typed client SDKs in TypeScript / Swift / Kotlin / Python, plus React hooks and a runnable frontend scaffold — all reading the SAME contract, so no two platforms disagree about a type.

A returned `Err` is answered `422`, or `409` for a conflict, by both servers, listed so in OpenAPI, and read by the generated clients as the typed `Err` (exhaustive frontend handling); a case's `@status` is answered by both servers and listed in OpenAPI and both clients, and its `@ui` is kept for a page to read; uploads and cursor pagination are first-class HTTP-boundary types. `identity` declares sign-in providers where every OAuth safe-default is mandatory — an insecure session is a compile error absent a loud opt-out, account-linking never silently merges by email, and a per-user connector token is a distinct credential from the login session.

<!-- corvid-context echo
agent echo_stream(message: String) -> Stream<String>:
    yield message
-->

```corvid in echo
public type Answer:
    text: String
    score: Int where between(0, 100)

identity app_users:
    provider google
    provider github
    provisioning:
        first_login: open
        tenant: fixed("public")

public agent classify(question: String) -> Answer:
    return Answer(question, 90)

public agent chat(message: String) -> Stream<String>:
    return echo_stream(message)
```

```bash
corvid contract app | openapi | ai        # the contract + its projections
corvid generate sdk --language ts|swift|kotlin|python
corvid generate frontend --framework react
corvid dev                                # a universal, contract-driven console
```

A running `corvid serve`, and a server `corvid build --target=server` made, also advertise their own surface at `/.well-known/corvid` and `/openapi.json`, with costs priced as each charges.

Spec: [Application Surface](../../docs/reference/inventions.md#the-application-surface)
Tour: `corvid tour --topic application-surface`
Proof: [contract + OpenAPI + SDK generators](../../crates/corvid-abi/src/app_contract.rs) + [core-semantics `contract.matches_compiled_surface`](../../docs/reference/core-semantics.md)
Non-scope: Corvid owns the AI-backend↔frontend boundary — it describes the surface precisely enough that existing frontends consume it safely; it does not become a frontend language or design your app's UI.

### The Complete Application Runtime

#### The Backend Proves Its Own Contract, Or Refuses To Start

The application surface makes a Corvid backend describe its interface; the complete application runtime proves it implements it. Every declared route shape executes through the interpreter — a path parameter (`path.id`), a typed query struct (`query.status`), and a typed JSON body (`body.item`) each run their handler body through the ordinary agent machinery, so effects, approval, provenance, and replay apply to route execution automatically. Malformed boundary input is a structured `400`, never a `500`. And the HTTP-boundary types execute: a `Stream<T>` route streams as Server-Sent Events (a `chunk` event per item, `completed` to close, `failed` with a sanitized `{error, detail}` on a server failure); an `Upload<Format>` body is parsed from multipart under its required source-declared `@upload(max_mb: N, mime: "...")` policy and read via `body.text()`/`bytes()`/`filename()`; a `Page<Item>` response built with `Page(items, next_cursor)` serves the `{items, next_cursor, has_more}` cursor envelope. Omitting an upload maximum is a compile error—there is no hidden runtime limit.

<!-- corvid-context imports
type ImportReceipt:
    rows: Int

agent import_rows(file: Upload<Csv>) -> ImportReceipt:
    return ImportReceipt(0)
-->

```corvid in imports
traces: none

server imports:
    timeout: 30s
    @upload(max_mb: 25, mime: "text/csv")
    route POST "/imports" body Upload<Csv> -> json ImportReceipt:
        return import_rows(body)
```

**Contract Closure** keeps the advertised surface and the runtime from ever drifting: before `corvid serve` binds a listener it asserts a runtime execution path exists for every route the contract advertises. A route it cannot yet serve is a startup error (`E5204`), never a silent runtime `501`. That mechanism carried the runtime to completion — route execution, streaming, uploads, pagination, and now **authorization enforcement** all serve. A `requires authenticated|role|permission` route resolves the caller's session to a verified typed `actor` and enforces tenant + role + permission (and CSRF double-submit on mutations) *before* the handler or any effect runs; an unauthenticated request is a `401` and an under-privileged one a `403`.

```bash
corvid serve examples/orders_api/src/main.cor   # path/query/body/stream/upload/page routes all execute
corvid serve secure_app.cor                        # STARTS — a `requires authenticated` route now serves
curl -i secure_app/secret                          # 401: the session is resolved and enforced before the handler
```

Spec: [The Complete Application Runtime](../../docs/reference/inventions.md#the-complete-application-runtime)
Tour: `corvid tour --topic contract-closure`
Proof: [route execution](../../crates/corvid-cli/src/serve_cmd/run_route.rs) + [authorization enforcement](../../crates/corvid-cli/src/serve_cmd/caller.rs) + [contract closure](../../crates/corvid-driver/src/contract_closure.rs) + [core-semantics `contract.runtime_closure`](../../docs/reference/core-semantics.md)
Non-scope: Closure grew in lockstep with the runtime — each step in building the runtime turned one capability on, and the interpreter tier is now complete; the refuse-to-start mechanism still guards any future capability and the native tier. Native-tier route execution is later work.

#### Cancel Fast, But Never Past a Point of No Return

A `parallel:` block runs its arms concurrently and fails fast — when one arm errors, the others are asked to stop. Corvid adds the guarantee that makes concurrent effects safe: **a branch past a non-reversible effect boundary is never cancelled.** The moment an arm dispatches an irreversible tool (a write, a `POST` — any effect whose composed row is `reversible: false`) it is shielded and runs to completion, even if a sibling failed; only arms that have done nothing irreversible are cancelled, and they stop at a tool-dispatch boundary *before* their next effect. Cancellation is cooperative, not a preemptive abort, so it holds that line without a race. And because live cancellation is timing-dependent, every block records each arm's outcome + reversibility + dispatch boundary, and Substitute-mode replay reproduces the exact run deterministically — a cancelled arm replays to its recorded boundary, a shielded arm reaches its recorded terminal, and non-cancelling blocks replay byte-identically.

Spec: [Cancel Fast, But Never Past a Point of No Return](../../docs/reference/inventions.md#parallel-cancellation)
Tour: `corvid tour --topic parallel-cancellation`
Proof: [the parallel scheduler](../../crates/corvid-vm/src/interp/stmt.rs) + [replay reproduction](../../crates/corvid-runtime/src/replay/mod.rs) + [core-semantics `parallel.cancellation_reversibility`](../../docs/reference/core-semantics.md)
Non-scope: Cooperative cancellation at tool-dispatch boundaries (an arm in a tight pure loop is not preempted); a tool is shielded exactly when it declares an irreversible effect.

#### OAuth Login That's Safe By Construction

Declare an `identity` block and `corvid serve` mounts the whole login surface — `/auth/{provider}/login`, `/callback`, `/logout`, `/session` — wired to Authorization Code + PKCE, a single-use signed state, an OIDC nonce, and JWKS verification, with a Secure/HttpOnly/SameSite session cookie. The invention is what the compiler makes you decide first: **how an unknown, verified user becomes an account.** An identity block that declares OAuth providers but omits its first-login policy is a compile error (`E5210 First-login policy required`) — no silent default, so an enterprise app can never accidentally ship open registration. You pick `open` (public signup) or `invited` (only against a pre-existing invitation); `approval_required` won't compile until the runtime can execute it. Identity is always established server-side and keyed on the provider's own authoritative id — `(issuer, subject)` from a verified ID token, or `(provider, user_id)` from a server-to-server userinfo fetch for OAuth2-only providers — never an email, never a caller-controlled claim.

```corvid
identity users:
    provider google
    provider github
    provisioning:
        first_login: invited          # omit this block → E5210, does not compile
        tenant: from_invitation
```

Spec: [First Login Is An Explicit Compile-Time Decision](../../docs/reference/inventions.md#first-login-is-an-explicit-compile-time-decision)
Tour: `corvid tour --topic oauth-login`
Proof: [the login routes](../../crates/corvid-cli/src/serve_auth/routes.rs) + [the provisioning executor](../../crates/corvid-runtime/src/auth/provisioning.rs) + [the E5210 checker gate](../../crates/corvid-types/src/checker/decl.rs)
Non-scope: The login/session and route-authorization runtime is complete; durable `approval_required` first-login provisioning remains a later slice.

#### Protocol-Typed Connectors

Declare an external API in source as a `connector` — base URL, `secret(...)` credentials (a bare-string credential is a parse error), and a reliability posture — and each `operation` is a callable tool with a declarative HTTP body. The mode is chosen at the boundary with **no default**: a connector declares the `modes` it may run in, the deployment picks one with `corvid run --mode`, and omitting `modes` (or selecting one the connector doesn't allow) is a compile error / startup refusal — a program can never reach a real provider by silence. How long a request may take and where a redirect may send it are declared the same way: `timeout:` and `redirects:` are required, and a redirect never carries the credential to another origin. The **same unchanged file** runs three ways: `mock` evaluates the compiled `mock:` payload, `real` makes the HTTP request (the credential resolves at dispatch into a header and never enters the IR, a trace, or an error), and `replay` serves a recorded interaction and never falls through to a real call. Because an operation IS a tool, the moat composes: a `dangerous` operation still needs `approve`, and `on status <code> -> Variant` turns an HTTP status into a typed `Result` error the compiler makes you handle.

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
    timeout: 10s                          # omit → compile error; no default
    redirects: never                      # never | same_host | allowed_hosts
    published: no                         # omit → compile error; no default
    rate_limit: 60 per 60s
    modes: [mock, replay, real]           # omit → compile error; no default
    operation get_repo(owner: String, repo: String) -> Result<Repo, GithubError> uses http_read:
        GET "/repos/{owner}/{repo}"
        on status 404 -> NotFound          # HTTP status → typed Err variant
        mock: Ok(Repo("corvid"))
```

Spec: [Protocol-Typed Connectors](../../docs/reference/inventions.md#protocol-typed-connectors)
Tour: `corvid tour --topic connectors`
Proof: [the connector modes](../../crates/corvid-driver/tests/connector_modes.rs) + [the request builder](../../crates/corvid-runtime/src/connectors.rs) + [status→error coherence](../../crates/corvid-types/src/checker/decl.rs)
The runtime enforces the declared modes, credentials, network access, errors and retry rules. Checks for changes in live replies and isolation of affected jobs are planned.

#### Verified Provider Protocols

Some provider calls don't finish when the response arrives — you submit, and the work happens later. Everywhere else that's a hand-rolled poll loop, and the poll loop is where the bugs live: the timeout nobody tuned, the retry that submits a second job, the restart that loses the work. An `async:` block declares the **temporal contract** instead, and the compiler proves it: statuses declared once, transition tables total, every state reaching a terminal, non-zero bounds, a non-mutating poll, and a mutating submit passing `dangerous` approval. The worst-case observation count multiplies the operation's cost, so **a protocol cannot poll its way past a `@budget`**. At runtime the intent is checkpointed *before* the submit leaves the process and the provider job id binds only from the JSON-decoded response, so **a crash cannot lose the work** and a job that already recorded its submit is never re-submitted on resume. The call returns only on a declared terminal state; a submit response is never mistaken for completion.

Cancelling is honest: exact before submit, compensated through a declared `cancel` endpoint after it, and explicitly *detached* when none is declared. Editing a protocol with intents in flight requires `on_protocol_change` — and you never bump a version number, because Corvid fingerprints the protocol graph and tells you *what* changed.

Exactly-once needs the provider's help, so Corvid makes you declare how to ask for it: `idempotency: intent via header "Idempotency-Key"` sends the intent key on the submit, and omitting it is a compile error. Durability alone cannot cover the window where the provider accepted a submit but the process died before recording it — only the provider can recognise the repeat, and only if it was given something to recognise.

```corvid-fragment
operation submit_shipment(order: String) -> Job dangerous uses http_write:
    POST "/shipments" body order
    async:
        statuses: [queued, processing, completed, failed]
        initial: queued
        terminal: [completed, failed]
        deadline: 600s                     # bounds the poll loop AND the budget
        deadline_target: failed
        idempotency: intent                # checkpointed before submit
        poll GET "/shipments/{id}"         # {id} binds from the DECODED response
        every: 30s
        cancel POST "/shipments/{id}/cancel"
        on_protocol_change: refuse         # omit → compile error; no default
        state queued:
            on processing -> processing
            on completed -> completed
            on failed -> failed
```

`corvid connectors simulate <file>` explores what a provider could do to you *before* you deploy — including the behaviours that never terminate on their own:

```text
[non_terminating] reporting `processing` forever holds the intent in `processing`;
  after 600s (20 observations) the declared deadline forces `failed`
[deadline_reachable] `failed` is reachable without the provider ever failing —
  a slow provider is enough
```

Spec: [Verified Provider Protocols](../../docs/reference/inventions.md#verified-provider-protocols)
Tour: `corvid tour --topic verified-provider-protocols`
Proof: [the durable lifecycle](../../crates/corvid-driver/tests/protocol_lifecycle.rs) + [the transition engine](../../crates/corvid-runtime/src/protocol.rs) + [the simulator](../../crates/corvid-runtime/src/protocol_simulate.rs)
Corvid checks the declared deadline and polling interval. It decodes the final result after the operation finishes, so an unexpected response can surface after the provider has accepted the job. Checking the reply before recording the job is planned.

#### Typed Tables With Revision-Checked Writes

A `table` is a record type stored in a database the program declares.
The `database` block must name its engine, location and tables, so where
data lives is always stated in source. Rows come back as typed records,
so renaming a column is a compile error at every read, and SQL text never
appears in source. Every row carries a database-maintained `revision`:
`Shelf.save(row)` writes only if the stored row still has the revision
the row was read at, and a conflict is an ordinary typed value holding
the row stored now. A query, `Shelf.where(s -> s.owner == owner)`
with optional `order_by`, `descending` and `take`, is a `List<Shelf>`
run as one parameterized query, and a condition the database cannot run
is a compile error. `corvid migrate plan` writes the migrations that
create and change declared tables. A rename (`renamed from`) and a drop
(`retired`) are declared, so the planner never mistakes one for the
other, and a change that would lose data is refused by name.

Money, time and bytes are columns the database compares exactly as
Corvid does, on SQLite and Postgres: `10 == 10.0` for a `Decimal`, and
instants in time order to the nanosecond. **Indexes follow the queries**:
a table is private to its module, so the compiler sees every query it
gets, and the planner creates the index each one needs (its equality
columns, then the column it orders or compares by), replaces it when the
query changes, and drops it when no query needs it. The migration names
the agents each index serves, so nobody maintains an index list beside
the code, and none goes stale.

```corvid
database library:
    engine: sqlite
    location: env("LIBRARY_DATABASE")

table Shelf:
    key shelf: Int
    title: String

agent store(renamed: Shelf) -> String:
    return match Shelf.save(renamed):
        Ok(saved) -> "saved revision " + saved.revision.to_string()
        Err(Changed(current)) -> "someone else changed the shelf first"
        Err(Deleted) -> "the shelf was removed"
```

A column's rule can be asked before a row is built:
`Shelf.title.check(text)` is `Ok(text)` or a `Refused` naming the field,
the rule and the sentence for a person, and an action that returns the
refusal answers its caller `400` in the shape a refused input has. It
runs alike on the interpreter, `corvid serve`, a native build and a
built server ([field rules](./field-rules.md#ask-a-rule-before-storing)).

Try it: `corvid tour --topic tables`. Reference: [Tables](./tables.md).

#### One Action for People and Assistants {#shared-actions}

An action is declared once: its typed input, who may call it, and whether
an assistant is offered it. The page's form, a one-click button, the JSON
API, the TypeScript client and an authorized assistant all use that one
definition, so there is no separate agent API:
- **The form is checked.** `form_for(move_card, MoveCard(...), "Move")`
  is checked against the action's input, so renaming a field of
  `MoveCard` is a compile error at the form, the client and the
  assistant's tool schema alike.
- **The assistant's line.** `assistants: confirm` makes each assistant
  call wait for the person. `assistants: allow` lets it run inside the
  person's own session, or through a grant the person made.
- **Grants.** `delegation: up_to 8 hours` caps how long a grant lasts.
  Each grant is checked at every call against what the person may do at
  that moment, so it never exceeds their authority, and revoking it
  stops it at once, ending any request it made that still waits for the
  person.
- **Other languages too.** The [market watchlist](../../examples/market_watchlist/README.md)
  gives a person, a Python script, a TypeScript program and an assistant
  the same two actions. Its test renames one field: once the clients are
  written again, mypy, pyright and `tsc` name each line that used it.
  The [guide](../guides/other-languages.md) shows each way.

<!-- corvid-context board
type MoveCard:
    card: Int
    position: Int

type Moved:
    card: Int
    position: Int

identity people:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("main")
    roles:
        editor: "board.edit"
-->

```corvid in board
action move_card(move: MoveCard, by: Caller) -> Moved requires permission("board.edit"):
    assistants: allow "Move a card to another column."
    return Moved(move.card, move.position)
```

A Corvid form and its generated TypeScript action method can also use the authenticated live connection already open on the page. The action retains its declared policy and approval. An interrupted caller can distinguish an unknown result from a refused action. [Live action dispatch](../proposals/live-action-dispatch.md)

The same form tells an assistant what is on a person's screen. A read action offered with `assistants: allow` returns a typed record, and that record is the declaration of what the assistant may read: the board made by `corvid new board` returns its cards and the card the person has selected, and the page is built from the same action. This entry covers it; no second mechanism was added. [The board's screen](../proposals/the-board-tells-an-assistant-what-is-selected.md), [declared screen state](../proposals/declared-screen-state.md).

Try it: `corvid tour --topic shared-actions`. Reference: [`corvid serve` actions](./cli.md), [Shared actions](../proposals/shared-actions.md), [Assistant authority](../proposals/assistant-authority.md).
