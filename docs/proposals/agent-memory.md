# Agent memory: typed, scoped, provable and forgettable

**Status:** draft 2026-11-30, backend and AI session. It is roadmap item B44 (long-term memory), brought forward in design at the owner's request. Building waits on [agent activity](agent-activity.md) AA-1 and AA-2, because a memory write is an action and its undo is that undo. The syntax is grammar shared with frontend development; it is posted for frontend review as item 19 of [the review brief](frontend-review-2026-11-27.md).

## Why memory is weak elsewhere, and what Corvid can do instead

Research on 2024–2026 systems found the same failures over and over: Letta/MemGPT, mem0, Zep/Graphiti, LangGraph/LangMem, ChatGPT and Claude memory, Vertex Memory Bank and Microsoft 365 Copilot. The sources are listed at the end.

- **Poisoning persists.** Content injected through ordinary queries lands in memory and steers later sessions. MINJA reached 98% injection success, and moderation filters mostly miss it.
- **Memories leak** across users and tenants when scope is a runtime string.
- **Writing loses more than reading.** Systems that keep only extracted facts lose information and invent some. In an independent LongMemEval reproduction, keeping the raw evidence beside the facts scored best (86.5%), and recall of what the assistant itself had said rose from 72% to 100%.
- **Stale facts beat newer ones** when memory is overwritten in place, instead of retiring the old fact with a time window.
- **Forgetting is incomplete.** Embeddings, derived facts and backups survive "forget", and people cannot see what is held about them. Copilot does not audit memory actions.

Every one of these is a fact the compiler can see, or a step the runtime already records, so Corvid can design them out:

| Failure | Corvid's answer |
| --- | --- |
| Poisoning | Every memory records how much it is trusted. A memory from a tool result or web text is `unverified`: it is never recalled into a prompt unasked, and it cannot drive an irreversible action without approval. |
| Leaks | A memory store declares whose memory it is (`for person`, `for tenant`, `for agent`, `for conversation`). The compiler checks every read and write against the caller, and leaving the scope out is a compile error. |
| Lost or invented facts | A fact must name its evidence. The raw evidence is kept, and recall returns the fact with its evidence. A fact a model extracted stays `inferred` and can never become `Grounded`. |
| Stale facts | Facts are bi-temporal: when each was true, and when it was learned. A newer fact closes the old one's window, nothing is overwritten, and `as of` questions are answered. |
| Incomplete forgetting | Forgetting a memory forgets its evidence, its embedding and every fact derived from it, and leaves an audit tombstone. A person sees and edits everything held about them through generated actions. |

## The design in a program

```corvid
type Preference:
    topic: String
    choice: String

memory tastes for person:
    remembers: Preference
    keep: 365 days
    assistants: confirm "Remember what this person prefers."

prompt suggest(request: String, known: List<Recalled<Preference>>) -> String:
    "Suggest something for: {request}. Known preferences: {known}"

action plan_dinner(request: String, by: Caller) -> String requires authenticated:
    known = tastes.recall(request, take: 5)
    return suggest(request, known)

action note_preference(topic: String, choice: String, by: Caller) -> Remembered<Preference> requires authenticated:
    return tastes.remember(Preference(topic, choice), because: said_by(by))
```

- **`memory tastes for person:`** declares a store of typed facts. The scope is required: `for person`, `for tenant`, `for agent` or `for conversation`.
- **`keep:`** is required, as a duration or `until forgotten`. A store never keeps facts forever by silence.
- **`assistants:`** is the same line actions have. It says whether an assistant may recall from the store, and whether its writes need the person's confirmation. Leaving it out means no assistant reaches the store.
- **`tastes.remember(fact, because: evidence)`** needs evidence. `said_by(caller)` is the person's own words, which are `trusted`. A model's extraction from a turn is `inferred`. A tool result or fetched page is `unverified`. The answer is a `Remembered<T>`: the fact, its evidence, its trust and its validity window.
- **`tastes.recall(text, take: n)`** answers `List<Recalled<T>>`, each a fact with its evidence, trust, validity and score. It is ranked by meaning, words, recency and how often the fact proved useful, and it never includes `unverified` facts unless asked: `include: unverified`. `as of: date` answers what was true then.
- **`tastes.replace(old, new, because:)`** retires `old` from now on and keeps it in history. `tastes.forget(item)` removes the fact, its evidence, its embedding, and every fact derived only from it.

## How each tier gets it

- **Backend.** A store is tables the runtime owns: an append-only evidence log, typed fact rows with `valid_from`, `valid_to` and `recorded_at`, and an `Embedding<m>` column searched with the existing `nearest`. Scope is a column the runtime fills from the verified caller, so no source code ever writes it. Every operation is traced, priced under `@budget` (embedding and extraction both cost) and replayed from the recording: a replayed run recalls exactly what the original recalled.
- **Frontend.** Serve offers each person "what is remembered about me" with no app code. `GET /__memory` lists every store's facts for the caller, each with its evidence, trust and when it was learned. There are edit and forget actions for each fact, and "forget everything" for each store. The contract lists the stores, their scopes, retention and assistant lines, so a page knows what to show. A memory write appears in the [activity history](agent-activity.md), and its undo is that undo.
- **AI.** An assistant recalls typed facts with their provenance and trust, never loose text pasted into a prompt. It writes only through the store's `assistants:` line, under the person's confirmation when that line says `confirm`. Consolidation is a declared background job (`review tastes every day`): it checks inferred facts against their evidence, retires contradicted ones, and merges duplicates. Each change it makes is recorded as an activity entry the person can see and undo.

## Guarantees, each with a check

- **No cross-scope read or write.** The compiler refuses a recall or remember whose caller cannot be the store's scope. The runtime binds the scope from the verified caller.
- **No laundering.** `Recalled<T>` from an `inferred` or `unverified` fact cannot become `Grounded<T>`. A fact is grounded only when its evidence is a grounded source.
- **Quarantine.** An `unverified` fact is not recalled by default. A value derived from one cannot reach an irreversible tool without approval, the same rule `parallel` cancellation already follows for irreversible steps.
- **Complete forgetting.** A forget removes the evidence, the fact, its embedding and the facts derived from it in one transaction, then compacts. The audit log keeps a tombstone (who, which store, when), never the content.
- **Replay.** Every remember, recall, replace and forget is a recorded step, so a poisoned memory can be traced to the run that wrote it.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| A vector store library | Untyped text with no scope, provenance, trust or forgetting: the failures above. |
| Facts only, extracted by a model (mem0) | Loses information at write time and invents some. Kept here as an index over the evidence, never instead of it. |
| A memory block the agent rewrites freely (Letta core memory) | Fast, but unaudited and unscoped. An always-loaded summary can be added later as a derived view, under the same rules. |
| Overwrite on contradiction | Loses history and lets a stale write win a race. Bi-temporal validity is exact. |
| Plain `table` with conventions | Works today, but nothing enforces the scope, the evidence, the trust, retention or forgetting. Every app would rebuild them, differently. |

Simpler syntax considered: `memory tastes:` with the scope inferred from the first caller. This was rejected, because scope is a consequential policy and must be written.

## Slices

- [ ] M-1. The `memory` declaration, its required `for` scope and `keep:`, and the compiler's scope check. Store tables on SQLite and PostgreSQL; `remember` with evidence and trust; `recall` by meaning and words; `Remembered<T>` and `Recalled<T>` in every tier's generated clients.
- [ ] M-2. Bi-temporal validity, `replace`, and `as of`.
- [ ] M-3. Forgetting: the cascade, compaction, the audit tombstone and retention expiry. Serve's `/__memory` read, edit and forget, and the contract entries.
- [ ] M-4. Trust quarantine: `unverified` excluded from recall by default, and refused into irreversible tools without approval.
- [ ] M-5. Consolidation as a declared background job, recorded as activity entries.
- [ ] M-6. Proof against LongMemEval's categories (extraction, multi-session, temporal, knowledge updates, abstention) with recorded answers, plus a poisoning test in the style of MINJA that the quarantine stops.

## Non-scope

- An always-loaded memory summary. It is a later derived view.
- Cross-tenant shared memory.
- Learning procedures from feedback (procedural memory), which is a later store kind.

## Sources

- Letta/MemGPT: <https://docs.letta.com/guides/agents/architectures/memgpt>, <https://letta.com/blog/sleep-time-compute>
- mem0: <https://arxiv.org/abs/2504.19413>
- Zep/Graphiti: <https://arxiv.org/abs/2501.13956>
- LangGraph memory: <https://docs.langchain.com/oss/python/langgraph/memory>
- ChatGPT memory: <https://help.openai.com/en/articles/8590148-memory-faq>
- Claude memory tool: <https://platform.claude.com/docs/en/agents-and-tools/tool-use/memory-tool>
- Anthropic, components of agent memory: <https://anthropic.com/engineering/components-of-agent-memory>
- Vertex Memory Bank: <https://docs.cloud.google.com/agent-builder/agent-engine/memory-bank/overview>
- Microsoft 365 Copilot memory: <https://learn.microsoft.com/en-us/microsoft-365/copilot/copilot-personalization-memory>
- A-MEM: <https://arxiv.org/abs/2502.12110>
- CoALA: <https://arxiv.org/abs/2309.02427>
- WhenLoss: <https://arxiv.org/abs/2605.24579>
- Redis's independent LongMemEval reproduction: <https://redis.io/agent-memory-benchmark-report/>
- HaluMem: <https://arxiv.org/abs/2511.03506>
- MINJA: <https://arxiv.org/abs/2503.03704>
- Trust-scored memory retrieval: <https://arxiv.org/abs/2601.05504>
- Memory contamination: <https://arxiv.org/abs/2605.17830>
- LongMemEval: <https://arxiv.org/abs/2410.10813>
- Generative Agents: <https://arxiv.org/abs/2304.03442>
- Embeddings and GDPR erasure: <https://tianpan.co/blog/2026/04/20/gdpr-llm-memory-erasure-vector-database>
