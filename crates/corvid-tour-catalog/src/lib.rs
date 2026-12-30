//! Curated Corvid demo catalog.
//!
//! `TOPICS` is the canonical, test-backed, spec-linked set of
//! `.cor` demos. The CLAUDE.md invention-shipping contract requires
//! every Corvid-specific capability to ship a `corvid tour --topic
//! <name>` demo, so this list IS the curated example corpus — there
//! is no parallel one.
//!
//! Two consumers share this crate:
//! - `corvid-cli` renders the catalog for `corvid tour` (native,
//!   text + REPL).
//! - `corvid-browser` renders it for the playground examples picker
//!   (wasm). That is why this crate is wasm-clean: pure `&'static
//!   str` data plus a lookup, no native deps.
//!
//! See `docs/meta/playground-examples-contract.md` for how the
//! playground maps `TourTopic` onto its `ExampleMeta` wire format.

use serde::Serialize;

mod recorded_session;

pub use recorded_session::{recorded_session, RecordedAnswer, RecordedSession, RecordedStep, RECORDED_SESSIONS};

#[derive(Debug, Clone, Serialize)]
pub struct TourTopic {
    pub name: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub pitch: &'static str,
    pub spec: &'static str,
    pub roadmap: &'static str,
    pub test: &'static str,
    pub non_scope: &'static str,
    pub source: &'static str,
    /// What to type next and what it shows, written for the topics people
    /// meet first. A topic without one ends with a line named from its own
    /// declarations (`:inspect`, `:cost`).
    pub try_this: Option<TryThis>,
}

/// A topic's own next step: an edit to type at the REPL after the demo
/// loads, and the diagnostic code it makes the compiler answer with, which
/// `corvid-cli`'s `tour_plays` test types in and checks for.
#[derive(Debug, Clone, Serialize)]
pub struct TryThis {
    /// What the edit shows, as a sentence.
    pub says: &'static str,
    /// What to type, exactly.
    pub input: &'static str,
    /// The diagnostic code the compiler answers with.
    pub shows: &'static str,
}

pub const TOPICS: &[TourTopic] = &[
    TourTopic {
        name: "a-small-application",
        title: "A Small Application, Whole",
        category: "Whole-application building",
        pitch: "A task board in one file: a table that numbers its rows, a model call whose answer is a typed list, and three routes. Change it and see what Corvid says. Rename `title` in `Card`, or add a card to a column called `Finished`, and every place that breaks is pointed at.",
        spec: "docs/reference/tables.md",
        roadmap: "docs/launch/launch-plan.md",
        test: "crates/corvid-tour-catalog/src/lib.rs",
        non_scope: "This shows the program being checked, not run. To run a board like it, with a page, sign-in and an assistant, install Corvid and run `corvid new board`.",
        source: r#"database board:
    engine: sqlite
    location: "board.sqlite"

choice Column:
    Planned
    Doing
    Done

table Card in board:
    key id: Int numbered
    title: String where len_between(1, 80)
    column: Column

type NewCard:
    title: String where len_between(1, 80)

type Goal:
    goal: String where len_between(1, 200)

prompt plan(goal: String) -> List<NewCard>:
    "Break this goal into three to six short tasks: {goal}"

agent add_card(new: NewCard) -> Card:
    return Card.add(new.title, Planned)

agent plan_goal(goal: String) -> Int:
    for task in plan(goal):
        added = add_card(task)
    return Card.where(card -> card.column == Planned).count()

traces: none

server tasks:
    timeout: 30s
    route GET "/cards" -> json List<Card>:
        return Card.all().take(100)

    route POST "/cards" body NewCard -> json Card:
        return add_card(body)

    route POST "/plan" body Goal -> json Int:
        return plan_goal(body.goal)
"#,
        try_this: None,
    },
    TourTopic {
        name: "application-surface",
        title: "Define Once, Get Everything",
        category: "The application surface",
        pitch: "A Corvid backend describes its whole public interface as a machine-readable Application Contract — every public agent/prompt with its typed inputs and AI-native capabilities (streaming events, grounding, approvals, confidence, cost, latency), every exchanged type with its field refinements, typed error enums with @status codes, uploads, cursor pagination, and the identity providers with their guaranteed OAuth safe-defaults. From that ONE contract the compiler emits a standard OpenAPI 3.1 document, an AI-native `corvid-ai.json`, a universal `corvid dev` console, and typed client SDKs in TypeScript / Swift / Kotlin / Python (plus React hooks + a runnable frontend scaffold). Define the backend once; the frontend gets types, methods, streaming, auth, errors, and pagination for free, and no two platforms can disagree about a type's shape.",
        spec: "docs/reference/inventions.md#the-application-surface",
        roadmap: "Phase 51 application surface (51a-51r)",
        test: "crates/corvid-abi/src/app_contract.rs + ts_client.rs + sdk_gen.rs + frontend_gen.rs + dev_console.rs generator tests",
        non_scope: "Describes the AI-backend↔frontend boundary precisely enough that existing frontends consume it safely; it does not make Corvid a frontend language or design your app's UI.",
        source: r#"public type Answer:
    text: String
    score: Int where between(0, 100)

public type RefundError:
    @status(404)
    @ui(message: "We could not find this payment.")
    | PaymentNotFound
    | RefundWindowExpired(expired_at: String)

identity app_users:
    provider google
    provider github
    provisioning:
        first_login: open
        tenant: fixed("public")
    session:
        lifetime: 24h
        same_site: strict

public agent classify(question: String) -> Answer:
    return Answer(question, 90)

public agent chat(message: String) -> Stream<String>:
    return echo_stream(message)

tool echo_stream(m: String) -> Stream<String>
"#,
        try_this: None,
    },
    TourTopic {
        name: "tables",
        title: "Typed Tables With Revision-Checked Writes",
        category: "Executing I/O",
        pitch: "A `table` is a record type stored in a database the program declares: a `database` block must name its engine, location and tables, because where data lives is a decision the source states. Rows come back as typed records, so a renamed column is a compile error at every read, and SQL text never appears in source. Every row carries a database-maintained `revision`; `Shelf.save(row)` writes only if the stored row still has the revision the row was read at, and a conflict comes back as a typed value holding the row stored now. A query such as `Shelf.where(s -> s.owner == owner).order_by(s -> s.title).take(10)` is a `List<Shelf>` run as one parameterized query, and a condition the database cannot run is a compile error. `corvid migrate plan` writes the migrations that create and change declared tables; a rename (`renamed from`) and a drop (`retired`) are declared, so the planner never mistakes one for the other or drops data silently. An `atomic:` block's writes commit together or not at all, and the compiler keeps out anything the database cannot undo. The tour declares a table and the agents that list, read and rename shelves.",
        spec: "docs/reference/tables.md",
        roadmap: "B09 typed persistence (P1 to P4, P7a, P7b)",
        test: "crates/corvid-driver/tests/tables_e2e.rs + crates/corvid-driver/tests/tables_query.rs + crates/corvid-driver/tests/tables_atomic.rs + crates/corvid-cli/tests/tables_migrate.rs + crates/corvid-types/src/checker/tables.rs tests",
        non_scope: "SQLite and Postgres through the interpreter only; comparisons inside JSON-stored columns, MySQL and the native target are not built yet; table operations replay from the trace.",
        source: r#"database library:
    engine: sqlite
    location: env("LIBRARY_DATABASE")

table Shelf:
    key shelf: Int
    owner: String
    title: String

agent shelves_of(owner: String) -> List<Shelf>:
    return Shelf.where(s -> s.owner == owner).order_by(s -> s.title).take(10)

agent rename(shelf_id: Int, title: String) -> String:
    return match Shelf.get(shelf_id):
        None -> "there is no such shelf"
        Some(shelf) -> store(Shelf { title: title, ..shelf })

agent store(renamed: Shelf) -> String:
    return match Shelf.save(renamed):
        Ok(saved) -> "saved revision " + saved.revision.to_string()
        Err(current) -> "someone else changed the shelf first"
"#,
        try_this: None,
    },
    TourTopic {
        name: "shared-actions",
        title: "One Action for People and Assistants",
        category: "Whole-application building",
        pitch: "An action is declared once, with its typed input, who may call it, and whether an assistant is offered it. The page's form, a one-click button, the JSON API and an authorized assistant all use that one definition: `form_for(move_card, ...)` is checked against `MoveCard`, so renaming a field is an error at the form. `assistants: confirm` makes each assistant call wait for the person; `assistants: allow` lets it run inside the person's session or through a grant they made. `delegation: up_to 8 hours` caps how long a grant lasts, and a grant is always checked against the person's current authority, so it never exceeds what they may do.",
        spec: "docs/proposals/shared-actions.md",
        roadmap: "docs/backend-ai-roadmap.md",
        test: "crates/corvid-cli/tests/serve_actions.rs",
        non_scope: "Pending confirmations still survive a grant's revocation; `corvid act --server --token-file` and workers carrying a grant are not built yet; native builds refuse a program with a `Caller` parameter for now.",
        source: r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours

type Column:
    | Todo
    | Done

type MoveCard:
    card: Int
    to: Column
    position: Int where between(0, 500)

type Moved:
    card: Int
    position: Int

action move_card(move: MoveCard, by: Caller) -> Moved requires permission("board.edit"):
    assistants: allow "Move a card to another column."
    return Moved(move.card, move.position)

action archive_card(card: Int, by: Caller) -> Int requires permission("board.edit"):
    assistants: confirm "Archive a card."
    return card

agent board_controls(card: Int) -> String:
    move = form_for(move_card, MoveCard(card, Done, 0), "Move")
    archive = button_for(archive_card, card, "Archive")
    return move + archive
"#,
        try_this: None,
    },
    TourTopic {
        name: "calc",
        title: "Calcs the Compiler Runs",
        category: "Verification",
        pitch: "A `calc` only computes: it may call other calcs and pure builtins, and a tool, a prompt, an agent or an approval inside one is a compile error. Because it only computes, the compiler can run it. A calc called with constants is evaluated while compiling, by the interpreter that would run it, and a call that can never succeed is a compile error at the call. A calc that returns `Bool` can also be a field's rule, with a message for people: `sku: String where valid_sku else \"Use the format SKU-123456\"`. Every value of the field built in code satisfies the rule, and a constant that breaks it is a compile error.",
        spec: "docs/proposals/pure-functions-as-a-headline.md",
        roadmap: "docs/proposals/calc-refinements.md",
        test: "crates/corvid-driver/tests/calcs_at_compile_time.rs",
        non_scope: "A calc rule is enforced where the interpreter builds a value. Native code, values read from JSON, parameters and the browser refuse a calc rule by name until their slices land; none of them skips it. Names bound to constants are not followed at compile time.",
        source: r#"calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

calc share(total: Int, people: Int) -> Int:
    return total / people

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
    quantity: Int where between(1, 99)

agent each_pays(total: Int) -> Int:
    return share(total, 4)

agent place(sku: String, quantity: Int) -> Order:
    return Order(sku, quantity)
"#,
        try_this: Some(TryThis {
            says: "Call a calc with constants that can never work; the compiler runs it and refuses the call before the program runs:",
            input: "agent broke() -> Int:\n    return share(100, 0)\n",
            shows: "E0269",
        }),
    },
    TourTopic {
        name: "approve-gates",
        title: "Approve Before Dangerous",
        category: "Safety at compile time",
        pitch: "Dangerous actions are not library conventions. The compiler requires an explicit approval boundary before irreversible tools run. The approve label is the tool's name in either casing — `approve IssueRefund(id)` and `approve issue_refund(id)` both authorise tool `issue_refund`, since the checker normalises label and tool name to snake_case before comparing. Per-tool greppability is preserved: pick a casing convention and grep for it.",
        spec: "docs/internals/effect-spec/03-typing-rules.md",
        roadmap: "Phase 20 safety wave",
        test: "crates/corvid-types/src/lib.rs approval checker tests",
        non_scope: "Does not decide whether a human should approve; it proves the approval boundary exists.",
        source: r#"type Receipt:
    id: String

tool issue_refund(id: String) -> Receipt dangerous

agent refund(id: String) -> Receipt:
    approve IssueRefund(id)
    return issue_refund(id)
"#,
        try_this: Some(TryThis {
            says: "Write an agent that calls the dangerous tool without `approve`; the compiler refuses it before anything runs:",
            input: "agent careless(id: String) -> Receipt:\n    return issue_refund(id)\n",
            shows: "E0101",
        }),
    },
    TourTopic {
        name: "dimensional-effects",
        title: "Dimensional Effects",
        category: "Safety at compile time",
        pitch: "Effects are not flat tags. Cost, trust, reversibility, data, latency, confidence, and user dimensions compose with their own algebra.",
        spec: "docs/internals/effect-spec/02-composition-algebra.md",
        roadmap: "Phase 20a and Phase 20g",
        test: "crates/corvid-types/src/effects.rs composition tests",
        non_scope: "Does not make external providers honest; it proves the declared Corvid contract.",
        source: r#"effect llm_call:
    cost: $0.05
    trust: autonomous

prompt summarize(text: String) -> String uses llm_call:
    "Summarize {text}"

@budget($0.10)
@trust(autonomous)
agent summarize_twice(text: String) -> String:
    first = summarize(text)
    return summarize(first)
"#,
        try_this: Some(TryThis {
            says: "Declare a tool that needs a human and call it from an agent held to `@trust(autonomous)`; the trust dimension refuses it:",
            input: "effect human_review:\n    trust: human_required\n\ntool escalate(text: String) -> String uses human_review\n\n@trust(autonomous)\nagent rushed(text: String) -> String:\n    return escalate(text)\n",
            shows: "E0250",
        }),
    },
    TourTopic {
        name: "grounded-values",
        title: "Grounded<T> Provenance",
        category: "Safety at compile time",
        pitch: "A grounded return must flow from a retrieval source. At runtime the value carries the provenance chain that made it grounded.",
        spec: "docs/internals/effect-spec/05-grounding.md",
        roadmap: "Phase 20b",
        test: "crates/corvid-types/src/effects/grounded.rs tests",
        non_scope: "Does not prove the retrieved document is true; it proves the answer is sourced.",
        source: r#"effect retrieval:
    data: grounded

tool fetch_doc(id: String) -> Grounded<String> uses retrieval

prompt summarize(doc: Grounded<String>) -> Grounded<String>:
    "Summarize {doc}"

agent research(id: String) -> Grounded<String>:
    doc = fetch_doc(id)
    return summarize(doc)
"#,
        try_this: Some(TryThis {
            says: "Return a `Grounded<String>` that skips the retrieval tool; the compiler refuses the unsourced answer:",
            input: "agent unsourced(id: String) -> Grounded<String>:\n    return summarize(id)\n",
            shows: "E0209",
        }),
    },
    TourTopic {
        name: "strict-citations",
        title: "Strict Citation Contracts",
        category: "Safety at compile time",
        pitch: "A prompt can name the grounded context it must cite. The compiler proves the cited parameter is grounded; runtime checks the response.",
        spec: "docs/internals/effect-spec/05-grounding.md",
        roadmap: "Phase 20b cites ctx strictly",
        test: "crates/corvid-vm/src/tests/dispatch.rs citation tests",
        non_scope: "Strict citation checks text evidence; they do not judge source truth.",
        source: r#"effect retrieval:
    data: grounded

tool fetch_doc(id: String) -> Grounded<String> uses retrieval

prompt answer(ctx: Grounded<String>) -> Grounded<String>:
    cites ctx strictly
    "Answer from {ctx}"

agent cited(id: String) -> Grounded<String>:
    return answer(fetch_doc(id))
"#,
        try_this: None,
    },
    TourTopic {
        name: "provenance-propagation",
        title: "Provenance Propagation + @grounded_pure",
        category: "Safety at compile time",
        pitch: "Grounded values stay grounded as they flow through ordinary code: an operator whose operands are all grounded, or written in the program, gives a grounded result, and so does a call that returns one; the runtime delivers Value::Grounded wherever the type promises it. Mark an agent @grounded_pure and the compiler refuses every laundering shape — silent Grounded<T> -> T coercion, explicit .unwrap_discarding_sources(), and calls into agents that aren't themselves @grounded_pure. The moat composes through the call graph the same way @deterministic does.",
        spec: "docs/meta/grounded-propagation-design.md",
        roadmap: "Provenance Propagation phase",
        test: "crates/corvid-types/src/tests.rs grounded_pure_* tests + tests/corpus/combined_all.cor + tests/corpus/legacy_grounded_coercion.cor",
        non_scope: "@grounded_pure forbids laundering inside an agent body; it does not validate the truth of the cited source. Trust in the upstream retrieval is the operator's responsibility.",
        source: r#"effect retrieval:
    data: grounded

prompt audit() -> String uses retrieval:
    "Audit"

@grounded_pure
agent run() -> Grounded<String>:
    tail = audit()
    return "Summary: " + tail
"#,
        try_this: None,
    },
    TourTopic {
        name: "cost-budgets",
        title: "Compile-Time Budgets",
        category: "Safety at compile time",
        pitch: "Budget annotations are static constraints over the composed cost tree, not billing dashboards after the model call has run.",
        spec: "docs/internals/effect-spec/07-cost-budgets.md",
        roadmap: "Phase 20d",
        test: "crates/corvid-types/src/effects/cost.rs tests",
        non_scope: "Static budgets use declared costs; provider invoices still need operational reconciliation.",
        source: r#"effect cheap_call:
    cost: $0.05

prompt classify(text: String) -> String uses cheap_call:
    "Classify {text}"

@budget($0.10)
agent bounded(text: String) -> String:
    first = classify(text)
    return classify(first)
"#,
        try_this: Some(TryThis {
            says: "Add a third call to `bounded`; its worst-case cost passes the $0.10 budget, so the compiler refuses it:",
            input: "@budget($0.10)\nagent bounded(text: String) -> String:\n    first = classify(text)\n    second = classify(first)\n    return classify(second)\n",
            shows: "E0250",
        }),
    },
    TourTopic {
        name: "confidence-gates",
        title: "Confidence As A Dimension",
        category: "Safety at compile time",
        pitch: "Confidence composes by weakest link. Agents can require a floor, and trust gates can escalate when confidence drops.",
        spec: "docs/internals/effect-spec/06-confidence-gates.md",
        roadmap: "Phase 20e",
        test: "crates/corvid-types/src/tests.rs min_confidence tests",
        non_scope: "Confidence is only meaningful when model adapters provide calibrated signals.",
        source: r#"effect llm_decision:
    confidence: 0.95

tool search(query: String) -> String uses llm_decision

@min_confidence(0.90)
agent bot(query: String) -> String:
    return search(query)
"#,
        try_this: None,
    },
    TourTopic {
        name: "eval-traces",
        title: "Trace-Aware Evals",
        category: "AI-native ergonomics",
        pitch: "Evals can assert process, not just output. Corvid checks whether the agent called, approved, ordered, and spent as intended.",
        spec: "docs/internals/effect-spec/12-verification.md",
        roadmap: "Phase 20c",
        test: "crates/corvid-types/src/lib.rs eval assertion tests",
        non_scope: "This is language and checker support; the full eval runner is later workflow tooling.",
        source: r#"agent always_refund() -> Bool:
    return true

eval refund_accuracy:
    result = always_refund()
    assert result == true
"#,
        try_this: None,
    },
    TourTopic {
        name: "language-keywords",
        title: "AI-Native Keywords",
        category: "AI-native ergonomics",
        pitch: "Agents, tools, prompts, effects, approvals, models, evals, and streams are syntax the compiler can reason about.",
        spec: "docs/internals/effect-spec/01-dimensional-syntax.md",
        roadmap: "Phase 20 language surface",
        test: "crates/corvid-syntax/src/parser/tests.rs",
        non_scope: "Keywords do not replace ordinary general-purpose code; they make AI boundaries visible.",
        source: r#"model local:
    capability: basic

prompt say(name: String) -> String:
    requires: basic
    "Hello {name}"

agent hello(name: String) -> String:
    return say(name)
"#,
        try_this: None,
    },
    TourTopic {
        name: "streaming-effects",
        title: "Streaming Effects",
        category: "Streaming",
        pitch: "Streams are typed values that carry effects mid-flight. Budgets, confidence, provenance, and backpressure are not after-the-fact logs.",
        spec: "docs/internals/effect-spec/08-streaming.md",
        roadmap: "Phase 20f",
        test: "crates/corvid-vm/src/tests/stream.rs",
        non_scope: "Provider-native continuation depends on provider APIs; local typed fallback tokens are the shipped boundary.",
        source: r#"agent count() -> Stream<Int>:
    yield 1
    yield 2
"#,
        try_this: None,
    },
    TourTopic {
        name: "partial-streams",
        title: "Progressive Structured Streams",
        category: "Streaming",
        pitch: "Partial<T> lets the program read complete fields as they arrive while the rest of a structured stream is still forming.",
        spec: "docs/internals/effect-spec/08-streaming.md",
        roadmap: "Phase 20f Stream<Partial<T>>",
        test: "crates/corvid-types/src/tests.rs partial stream tests",
        non_scope: "Native codegen support for every partial-stream path is still bounded by backend parity work.",
        source: r#"type Plan:
    title: String
    body: String

agent read(snapshot: Partial<Plan>) -> Option<String>:
    return snapshot.title
"#,
        try_this: None,
    },
    TourTopic {
        name: "typed-item-streams",
        title: "Typed Items As The Model Writes Them",
        category: "Streaming",
        pitch: "A prompt that returns `Stream<Issue>` yields every issue the model lists, each one the moment its text is complete, held to `Issue` as a whole typed answer is. The model is asked for `{\"items\": [...]}`, and one reader reads it as it streams, from OpenAI, Anthropic, Gemini, Ollama or a local model, turning each provider's own form back to Corvid's on the way, so a page lists the first issue while the model writes the rest. A failure part-way ends the stream after the items already delivered. A replay yields the same items at the same points. A prompt that must be judged whole, with repair, strict citations, a judge, calibration, a dispatch clause or anything grounded, yields its items when the answer ends instead, so none of those guarantees is weakened.",
        spec: "docs/book/11-prompts.md#a-stream-of-typed-items",
        roadmap: "docs/proposals/typed-prompt-streams.md",
        test: "crates/corvid-vm/src/tests/stream.rs + crates/corvid-driver/tests/hosted_typed_streams.rs + crates/corvid-driver/tests/language_model_imports.rs + crates/corvid-runtime/src/llm/stream_items.rs + crates/corvid-runtime/src/llm/item_relay.rs",
        non_scope: "The interpreter only: native and WebAssembly builds do not stream prompts. Items of a nested list (`Stream<List<T>>`) arrive as whole lists, and `Stream<Partial<T>>` streams snapshots of one value instead.",
        source: r#"type Issue:
    line: Int
    message: String

prompt review(code: String) -> Stream<Issue>:
    "List the problems in this code, one issue per problem: {code}"

agent problems(code: String) -> List<Issue>:
    found: List<Issue> = []
    for issue in review(code):
        found.append(issue)
    return found
"#,
        try_this: None,
    },
    TourTopic {
        name: "stream-resume",
        title: "Typed Stream Resumption",
        category: "Streaming",
        pitch: "A ResumeToken<T> captures the typed stream element contract, so continuation cannot resume the wrong prompt shape.",
        spec: "docs/internals/effect-spec/08-streaming.md",
        roadmap: "Phase 20f resumption tokens",
        test: "crates/corvid-vm/src/tests/stream.rs resume tests",
        non_scope: "Provider-native session continuation waits on provider APIs; local fallback is shipped.",
        source: r#"prompt draft(topic: String) -> Stream<String>:
    "Draft {topic}"

agent capture(topic: String) -> ResumeToken<String>:
    stream = draft(topic)
    return resume_token(stream)

agent continue_it(token: ResumeToken<String>) -> Stream<String>:
    return resume(draft, token)
"#,
        try_this: None,
    },
    TourTopic {
        name: "stream-fanout",
        title: "Declarative Fan-Out / Fan-In",
        category: "Streaming",
        pitch: "Streams can split by structured fields and merge back with deterministic ordering, preserving typed stream effects.",
        spec: "docs/internals/effect-spec/08-streaming.md",
        roadmap: "Phase 20f fan-out/fan-in",
        test: "crates/corvid-types/src/tests.rs stream_split_merge_ordered_by_typechecks",
        non_scope: "Field-keyed split is shipped; first-class lambda extractors wait for function values.",
        source: r#"type Event:
    kind: String
    body: String

agent source() -> Stream<Event>:
    yield Event("b", "two")
    yield Event("a", "one")

agent fanout() -> Stream<Event>:
    groups = source().split_by("kind")
    return merge(groups).ordered_by("fair_round_robin")
"#,
        try_this: None,
    },
    TourTopic {
        name: "model-routing",
        title: "Typed Model Routing",
        category: "Adaptive routing",
        pitch: "Models are typed declarations with capability and policy dimensions. Prompt dispatch is checked against those model contracts.",
        spec: "docs/internals/effect-spec/13-model-substrate-shipped.md",
        roadmap: "Phase 20h",
        test: "crates/corvid-vm/src/tests/dispatch.rs",
        non_scope: "Does not benchmark model quality automatically; routing reports use recorded eval history.",
        source: r#"model fast:
    capability: basic

model deep:
    capability: expert

prompt answer(q: String) -> String:
    route:
        q == "hard" -> deep
        _ -> fast
    "Answer {q}"
"#,
        try_this: None,
    },
    TourTopic {
        name: "progressive-routing",
        title: "Progressive Refinement",
        category: "Adaptive routing",
        pitch: "A prompt can try cheap models first and escalate only when confidence falls below a typed threshold.",
        spec: "docs/internals/effect-spec/13-model-substrate-shipped.md#135-progressive-refinement-slice-e",
        roadmap: "Phase 20h slice E",
        test: "crates/corvid-vm/src/tests/dispatch.rs progressive tests",
        non_scope: "Thresholds are only meaningful when adapters report calibrated confidence.",
        source: r#"model cheap:
    capability: basic

model medium:
    capability: standard

model expensive:
    capability: expert

prompt classify(q: String) -> String:
    progressive:
        cheap below 0.80
        medium below 0.95
        expensive
    "Classify {q}"
"#,
        try_this: None,
    },
    TourTopic {
        name: "ensemble-voting",
        title: "Ensemble Voting",
        category: "Adaptive routing",
        pitch: "One prompt can dispatch to several models concurrently and fold the answers through a typed voting strategy.",
        spec: "docs/internals/effect-spec/13-model-substrate-shipped.md#137-ensemble-voting-slice-f",
        roadmap: "Phase 20h slice F",
        test: "crates/corvid-vm/src/tests/dispatch.rs ensemble tests",
        non_scope: "Majority voting is shipped; arbitrary custom vote functions are future language work.",
        source: r#"model opus:
    capability: expert

model sonnet:
    capability: expert

model haiku:
    capability: standard

prompt classify(q: String) -> String:
    ensemble [opus, sonnet, haiku] vote majority
    "Classify {q}"
"#,
        try_this: None,
    },
    TourTopic {
        name: "privacy-routing",
        title: "Jurisdiction And Privacy Dimensions",
        category: "Adaptive routing",
        pitch: "Model selection can carry regulatory dimensions such as jurisdiction, compliance, and privacy tier as typed model facts.",
        spec: "docs/internals/effect-spec/13-model-substrate-shipped.md#134-regulatory--compliance--privacy-dimensions-slice-d",
        roadmap: "Phase 20h slice D",
        test: "crates/corvid-types/src/effects.rs dimension law tests",
        non_scope: "The compiler enforces declared routing facts; legal compliance still requires operational controls.",
        source: r#"model eu_private:
    jurisdiction: eu_hosted
    compliance: gdpr
    privacy_tier: strict
    capability: expert

model us_fast:
    jurisdiction: us_hosted
    privacy_tier: standard
    capability: basic
"#,
        try_this: None,
    },
    TourTopic {
        name: "replay-receipts",
        title: "Replay And Receipts",
        category: "Verification",
        pitch: "Executions become evidence. Traces, replay, trace-diff, and signed receipts turn behavior changes into reviewable artifacts.",
        spec: "docs/internals/effect-spec/14-replay.md",
        roadmap: "Phase 21 and Phase 22",
        test: "crates/corvid-cli/tests/bundle_verify.rs",
        non_scope: "A receipt is cryptographic evidence of observed behavior, not a formal proof of all possible runs.",
        source: r#"@deterministic
@replayable
agent classify(text: String) -> String:
    return text
"#,
        try_this: None,
    },
    TourTopic {
        name: "replay-quarantine",
        title: "Replay Quarantine For Durable Jobs",
        category: "Verification",
        pitch: "An `@replayable` durable job records a typed JSONL trace on its first run. `corvid jobs replay --source <path>.cor --job <id>` reproduces the run from the trace — and during that replay every side-effect surface (LLM, HTTP, application store writes, file writes) refuses to escape the process. Recorded calls substitute from the trace; unrecorded ones fail closed with a typed `QuarantineViolation` naming the surface. Differential replay can opt into live LLM calls; the default closes everything.",
        spec: "docs/phases/phase-38-replay-quarantine.md",
        roadmap: "Phase 38 audit-correction track 35V2-P38-C-replay-quarantine",
        test: "crates/corvid-runtime/tests/replay_quarantine_corpus.rs",
        non_scope: "Quarantine ensures no real side effect escapes during a Substitute-mode replay; it does not verify that the original recording itself was correct, and it does not extend to surfaces the runtime does not own (e.g. raw process spawns outside `IoRuntime`).",
        source: r#"@replayable
agent daily_brief(user_id: String) -> String:
    return "brief for " + user_id
"#,
        try_this: None,
    },
    TourTopic {
        name: "effect-registry",
        title: "Proof-Carrying Dimension Registry",
        category: "Verification",
        pitch: "Corvid can distribute pieces of the effect algebra as signed artifacts with law checks, proofs, and regression programs.",
        spec: "docs/internals/effect-spec/dimension-artifacts.md",
        roadmap: "Phase 20g invention #9",
        test: "crates/corvid-driver/src/dimension_registry.rs tests",
        non_scope: "The registry distributes declarations, not executable code or unverified trust.",
        source: r#"effect local_policy:
    data: pii
    reversible: true

tool read_profile(id: String) -> String uses local_policy

agent profile(id: String) -> String:
    return read_profile(id)
"#,
        try_this: None,
    },
    TourTopic {
        name: "adversarial-tests",
        title: "Adversarial Bypass Testing",
        category: "Verification",
        pitch: "The compiler ships with a bypass-attempt taxonomy so AI can attack Corvid's own effect system in CI.",
        spec: "docs/internals/effect-spec/adversarial-taxonomy.md",
        roadmap: "Phase 20g adversarial generator",
        test: "crates/corvid-driver/src/adversarial.rs tests",
        non_scope: "Live LLM generation expands the corpus; deterministic seeds remain the safety gate.",
        source: r#"effect transfer_money:
    trust: human_required
    reversible: false

tool refund(id: String) -> String dangerous uses transfer_money

@trust(human_required)
agent safe_refund(id: String) -> String:
    approve Refund(id)
    return refund(id)
"#,
        try_this: None,
    },
    TourTopic {
        name: "file-io",
        title: "Executing File-I/O Surface",
        category: "Executing I/O",
        pitch: "Corvid's std/io tools execute real filesystem operations through a runtime-enforced [io] root confinement. Paths that escape the root are refused; calls inside @deterministic agents are rejected at typecheck; replay-mode writes never reach the live filesystem. Recoverable failures — a policy refusal, a missing file, an OS error — return honest Err values naming the cause instead of trapping, so agents can branch on them. The security boundary is declared in corvid.toml and signable through the cdylib's claim manifest.",
        spec: "docs/reference/stdlib/io.md",
        roadmap: "Phase 33S1 executing file-I/O surface",
        test: "crates/corvid-runtime/tests/executing_io_tools.rs + crates/corvid-runtime/src/io.rs IoToolPolicy tests + crates/corvid-runtime/tests/replay_quarantine_corpus.rs replay_blocks_executing_io_* fixtures",
        non_scope: "Confines paths to the declared [io] root; does not police what user code does with the read contents.",
        source: r#"import "std:io" use io_read_text, io_write_text, FileReadEnvelope, FileWriteEnvelope

agent persist_summary(date: String, body: String) -> Result<String, String>:
    written: FileWriteEnvelope = io_write_text(date + ".txt", body)?
    return Ok(date)

agent load_summary(date: String) -> Result<String, String>:
    file: FileReadEnvelope = io_read_text(date + ".txt")?
    return Ok(file.contents)
"#,
        try_this: None,
    },
    TourTopic {
        name: "injection-taint",
        title: "Prompt Injection Is a Compile Error",
        category: "Trusted Agents",
        pitch: "OWASP's #1 LLM risk, answered by the type system. An effect declared `data: untrusted` marks its results (retrieved documents, user messages, untrusted MCP output) as `Tainted<T>`. Taint is contagious — concatenation preserves it, and a prompt that reads tainted content produces tainted output (the LLM read attacker-controlled text). `Tainted<T>` is never assignable to `T`, and passing it to an approval-requiring call (a `dangerous` tool, or one at supervisor/human trust) is a COMPILE ERROR. The only way through is the explicit, greppable `trusted(expr)` boundary — one reviewable place a human asserts the value was constrained. It is `Grounded<T>`'s provenance machinery inverted: instead of tracking where trusted data came from, it tracks where untrusted data must not go.",
        spec: "docs/meta/50i-injection-taint-design.md",
        roadmap: "Slice 50i injection-taint-v1",
        test: "crates/corvid-types/src/tests.rs (tainted_prompt_output_cannot_reach_dangerous_tool, trusted_boundary_unwraps_taint_to_reach_dangerous, direct_untrusted_source_cannot_reach_dangerous_tool, untrusted_concatenation_stays_tainted)",
        non_scope: "Compile-time flow property only; content-based injection DETECTION (is this text a jailbreak?) is the complementary `with judged` runtime guard. v1 taints whole values, not struct fields; implicit sanitizer typing (recognizing a guard cleared the taint without `trusted(...)`) is v2.",
        source: r#"effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content

effect send_money:
    trust: human_required
    reversible: false

tool pay(recipient: String, amount: Float) -> String dangerous uses send_money

prompt extract_recipient(page: String) -> String:
    "Who should be paid, per this page? {page}"

agent assistant(url: String) -> Result<String, String>:
    page = fetch_page(url)
    recipient = extract_recipient(page)
    safe = trusted(recipient)
    approve Pay(safe, 100.0)
    return Ok(pay(safe, 100.0))
"#,
        try_this: None,
    },
    TourTopic {
        name: "replay-safe-secrets",
        title: "Replay-Safe Secret Access",
        category: "Executing I/O",
        pitch: "secret_read is secret access with the trace problem actually solved: the program receives the real value, but the recorded ToolResult carries a redacted copy (traces NEVER persist secret values — a RuntimeChecked guarantee), and Substitute-mode replay re-reads the live environment instead of substituting, so a rotated credential diverges honestly instead of replaying a value the trace never stored. A missing secret is Ok with present: false — absence is a modeled state, not a crash. secret_read hands the program a plain String, so forwarding it into another tool's arguments records it there; `secret(name)` closes that channel by returning a `Secret` instead (see `corvid tour --topic secrets`).",
        spec: "docs/reference/stdlib/secrets.md",
        roadmap: "Slice 48a executing-secrets-and-cache",
        test: "crates/corvid-driver/tests/executing_secrets_cache_through_driver.rs + crates/corvid-runtime/tests/replay_quarantine_corpus.rs::replay_rereads_secret_from_live_environment",
        non_scope: "Env-backed reads only. The text comes back as a String, so the program is responsible for where it goes; use `secret(name)` and the `Secret` type when it must never reach a trace, a prompt or a log.",
        source: r#"import "std:secrets" use secret_read, SecretReadEnvelope

agent api_key() -> Result<String, String>:
    key: SecretReadEnvelope = secret_read("ANTHROPIC_API_KEY")?
    if not key.present:
        return Err("set ANTHROPIC_API_KEY")
    return Ok(key.value)
"#,
        try_this: None,
    },
    TourTopic {
        name: "secrets",
        title: "Secrets That Never Reach a Trace, a Prompt or a Log",
        category: "Safety at compile time",
        pitch: "A webhook signing key, a password or an API token is a `Secret`: the program can use it but never reveal it. `secret(name)` from std/secrets reads one from the environment. Two secrets compare with `==`, in constant time, so checking a supplied token cannot leak it byte by byte; a secret can be handed to the tool that needs it, alone or inside a record. Everything else is a compile error that says why: no `to_string`, no `+`, no mixing with text, no JSON form, no route body or response, no store field or table column, no prompt parameter or result (no secret can reach a model), no `ask`/`choose`, and `main` may not return one. A tool that takes a `Secret` receives the text, while every record of the call holds `<redacted>` in that position: the ToolCall event, approvals, step events, replay and the exports built from the trace. A tool that echoes the secret back is scrubbed to `<redacted>` in the trace, not in what the program receives, and replaying that result warns. Replay re-reads the secret from the environment and matches the redacted argument, so a recorded run replays without the trace ever holding the text. The application contract leaves every secret field out, so no client or SDK has a field to read. `random_token(32)` from std/crypto issues a key that is a `Secret` from birth: the trace records `<redacted>`, the owner receives it once through a tool that takes a `Secret`, and only `hash_password(key, owasp_2023())` is kept; replay draws a fresh token and warns. `password.verify_password(hash)` checks one in constant time and is pure.",
        spec: "docs/reference/cryptography.md#secrets",
        roadmap: "B04 cryptography, slices 2 to 4",
        test: "crates/corvid-types/src/tests/secrets.rs + crates/corvid-vm/src/tests/secrets.rs + crates/corvid-vm/src/tests/hmac.rs + crates/corvid-driver/tests/secret_values.rs + crates/corvid-driver/tests/webhook_verification.rs + crates/corvid-vm/src/tests/passwords.rs + crates/corvid-driver/tests/tokens_and_passwords.rs + crates/corvid-runtime/src/secret_arguments.rs tests",
        non_scope: "Native code does everything with a secret except pass it to a tool of the program's own, which runs on the interpreter because native tool calls record their arguments without redaction. Environment-backed secrets only (no vault). A tool's own logging of the text it receives is outside the program's control. A route response cannot show a freshly issued key yet (deliver it through a tool); an encrypted table column is not built yet.",
        source: r#"import "std:secrets" use secret
import "std:crypto" use random_token, hash_password, owasp_2023

type Delivery:
    body: String
    signature: String

tool sign_webhook(key: Secret, body: String) -> String
tool post_delivery(delivery: Delivery) -> Bool

agent deliver(body: String) -> Result<Bool, String>:
    key = secret("WEBHOOK_KEY")?
    signature = sign_webhook(key, body)
    return Ok(post_delivery(Delivery(body, signature)))

agent token_matches(supplied: Secret) -> Result<Bool, String>:
    expected = secret("API_TOKEN")?
    return Ok(supplied == expected)

tool deliver_key(owner: String, key: Secret) -> Bool

agent issue_api_key(owner: String) -> String:
    key = random_token(32)
    delivered = deliver_key(owner, key)
    return hash_password(key, owasp_2023())

agent key_matches(presented: Secret, stored_hash: String) -> Bool:
    return presented.verify_password(stored_hash)
"#,
        try_this: None,
    },
    TourTopic {
        name: "provenance-cache",
        title: "Provenance-Keyed Cache",
        category: "Executing I/O",
        pitch: "cache_put / cache_get / cache_invalidate / cache_invalidate_provenance — an in-run cache whose eviction composes with Corvid's provenance story: every entry can carry the provenance key of the source it was derived from, and one cache_invalidate_provenance call drops everything computed from a source the moment that source changes, across namespaces. Addressed by (namespace, subject), one entry per address, misses are Ok values with hit: false. All four tools record and replay-substitute as ordinary tool events, so replayed runs observe identical cache behavior.",
        spec: "docs/reference/stdlib/cache.md",
        roadmap: "Slice 48a executing-secrets-and-cache",
        test: "crates/corvid-driver/tests/executing_secrets_cache_through_driver.rs",
        non_scope: "In-memory, per-run scope; durable cross-process caching is a different feature. String values in v1 (JSON-encode richer shapes via std/json).",
        source: r#"import "std:cache" use cache_put, cache_get, CacheLookupEnvelope

agent cached_summary(doc_id: String, body: String) -> Result<String, String>:
    found: CacheLookupEnvelope = cache_get("summaries", doc_id)?
    if found.hit:
        return Ok(found.value)
    summary = body.substring(0, 80)
    cache_put("summaries", doc_id, summary, "", "doc:" + doc_id)?
    return Ok(summary)
"#,
        try_this: None,
    },
    TourTopic {
        name: "governed-retrieval",
        title: "Governed Retrieval",
        category: "Executing I/O",
        pitch: "rag_ingest and rag_search are retrieval with the moat attached: index paths resolve through the same [io] root policy as file I/O (fails closed), every failure is a typed Err value instead of a trap, every retrieved chunk carries its provenance key, and the calls are traced + replay-substituted like every executing tool — the embedder never fires on replay. A search by meaning needs an embedder and is refused by name without one; word matching is asked for by name with rag_search_keywords.",
        spec: "docs/reference/stdlib/rag.md",
        roadmap: "Slice 46g rag-stdlib-dispatch",
        test: "crates/corvid-driver/tests/executing_rag_through_driver.rs",
        non_scope: "No PDF/HTML loaders on the tool surface (runtime loaders exist for embedders); no reranking; effect-level Grounded<T> wrapping waits for cross-module provenance composition (post-v1.0) — provenance travels explicitly in the envelope values.",
        source: r#"import "std:rag" use rag_ingest, rag_search_keywords, RagChunkEnvelope

agent remember(note: String) -> Result<Int, String>:
    return rag_ingest("index.sqlite", "note-1", "notes", note, 200)

agent recall(question: String) -> String:
    found: Result<List<RagChunkEnvelope>, String> = rag_search_keywords("index.sqlite", question, 3)
    hits: List<RagChunkEnvelope> = found.unwrap_or([])
    if hits.length() > 0:
        return hits[0].text
    return "nothing indexed yet"
"#,
        try_this: None,
    },
    TourTopic {
        name: "mcp",
        title: "MCP With Governance",
        category: "Executing I/O",
        pitch: "Corvid consumes Model Context Protocol tool servers through ONE governed surface: mcp_call(server_name, tool_name, args_json). A bare MCP client is commodity — the invention is that every MCP call arrives GOVERNED: servers declared in corvid.toml are UNTRUSTED BY DEFAULT, so their calls go through the runtime approver before any transport I/O (mark trust = \"autonomous\" to loosen explicitly); every call is traced and replay-substituted (a replayed run never contacts a server and never prompts); costs ride the effect row into @budget; and every failure — unknown server, transport error, JSON-RPC error, tool-side isError, APPROVAL DENIAL — is an Err value, never a trap. stdio (spawned process, cached connection) and HTTP transports.",
        spec: "docs/reference/stdlib/mcp.md",
        roadmap: "Slice 46f mcp-client",
        test: "crates/corvid-runtime/tests/mcp_integration.rs",
        non_scope: "Client only — serving Corvid tools over MCP is post-v1.0. No compile-time tool introspection (per-tool typed imports); pair mcp_call with std/json typed accessors to decode structured output. SSE server transport streaming not in v1.",
        source: r#"import "std:mcp" use mcp_call

agent list_notes() -> String:
    found: Result<String, String> = mcp_call("notes", "list", "{}")
    return found.unwrap_or("server unavailable or denied")
"#,
        try_this: None,
    },
    TourTopic {
        name: "parallel",
        title: "Governed Concurrency",
        category: "AI-native ergonomics",
        pitch: "parallel: runs two or more named arms CONCURRENTLY and joins when all complete — and every governance guarantee survives the concurrency. Arm costs SUM into the enclosing @budget (parallelism hides latency, not money). Each arm's trace events buffer and flush IN ARM ORDER at the join, so the recorded trace reads like sequential execution and corvid replay reproduces a concurrent run deterministically with the ordinary sequential cursor — zero trace-schema changes. Failures are arm-ordered too: the first failed arm by position, not by completion time. No other language replays concurrent LLM calls deterministically.",
        spec: "docs/meta/46e-parallel-design.md",
        roadmap: "Slice 46e parallel-construct",
        test: "crates/corvid-vm/src/tests/parallel.rs::parallel_trace_is_arm_ordered_and_replays_identically",
        non_scope: "Racing/select, timeouts, cancellation, streaming arms, and arbitrary statement bodies per arm are post-v1.0 — each arm is one call; wrap richer logic in an agent.",
        source: r#"agent fetch_weather(city: String) -> String:
    return "sunny in " + city

agent fetch_news(city: String) -> String:
    return "quiet in " + city

agent brief(city: String) -> String:
    parallel:
        weather = fetch_weather(city)
        news = fetch_news(city)
    return weather + " / " + news
"#,
        try_this: None,
    },
    TourTopic {
        name: "deterministic-time",
        title: "Deterministic Time & Randomness",
        category: "Executing I/O",
        pitch: "Corvid's std/time and std/random surfaces make clock reads and random draws TOOLS, not builtins. That single decision buys the whole reproducibility story: tool calls are traced and substituted from the recorded trace under replay, so an agent that read 2026-07-11T08:30:00Z or drew 0.42 reads and draws exactly those values on every re-run — and the checker rejects clock/dice reads inside @deterministic bodies at compile time with zero extra machinery. Durations are plain Int milliseconds (ordinary checked arithmetic IS the duration API). The pure math methods (abs, min, max, pow, sqrt, floor, ceil, round) live on the builtin-method table and never touch the trace.",
        spec: "docs/reference/stdlib/time.md",
        roadmap: "Slice 45m datetime-and-math-builtins",
        test: "crates/corvid-driver/tests/executing_time_through_driver.rs + crates/corvid-runtime/tests/replay_quarantine_corpus.rs::replay_substitutes_recorded_time_and_random",
        non_scope: "UTC only — no timezone database or calendar arithmetic surface; no seeded PRNG (reproducibility comes from replay, not seed management).",
        source: r#"import "std:time" use time_now_utc, time_format_iso
import "std:random" use random_int

agent schedule_followup(days: Int) -> String:
    now = time_now_utc()
    return time_format_iso(now.epoch_ms + days * 86400000)

agent roll() -> Int:
    return random_int(1, 6)
"#,
        try_this: None,
    },
    TourTopic {
        name: "json",
        title: "Executing JSON Surface (Opaque + Typed)",
        category: "Executing I/O",
        pitch: "Corvid ships BOTH shapes a batteries language needs for JSON: an opaque JsonValue + typed accessors from std/json for dynamic JSON (LLM responses, polymorphic APIs, debug tooling) AND typed decoding for typed APIs — `User.from_json(text)` decodes into a declared record through the same public mapping HTTP routes and OpenAPI use, returning a JsonError that names the failing field's path, and `value.to_json()` encodes any value. Two RuntimeChecked guarantees hold structurally — parse-safety (malformed input returns Result::Err, never panics) and field-type-safety (shape mismatches return Result::Err, never coerce or panic). The tour reads a field through the opaque path and decodes the same text into a User record. NO Python glue required.",
        spec: "docs/reference/stdlib/json.md",
        roadmap: "Phase 33R5b executing JSON surface + B01 typed JSON",
        test: "crates/corvid-driver/tests/executing_json_through_driver.rs + crates/corvid-driver/tests/typed_json_e2e.rs + crates/corvid-runtime/src/json.rs tests + crates/corvid-runtime/tests/replay_quarantine_corpus.rs::replay_does_not_block_executing_json_*",
        non_scope: "JsonValue, its reads and JsonBuilder build natively, as do T.from_json, T.from_json_strict and value.to_json(), through the same mapping; so do a prompt, a program's own tool, a connector operation, a route and a job that take or answer a JsonValue; a built program still refuses an action that does, and a table column of one. No JSON Path / JSONata / JMESPath query language; nested access via json_get_object chains.",
        source: r#"type User:
    id: Int
    email: String

import "std:json" use json_parse, json_get_int

agent opaque_path(text: String) -> Result<Int, String>:
    parsed = json_parse(text)?
    id = json_get_int(parsed, "id")?
    return Ok(id)

agent typed_path(text: String) -> Result<Int, String>:
    user = User.from_json(text).map_err(e -> e.message)?
    return Ok(user.id)
"#,
        try_this: None,
    },
    TourTopic {
        name: "sqlite",
        title: "Executing SQLite Surface",
        category: "Executing I/O",
        pitch: "Corvid's std/db tools perform real SQLite operations through three load-bearing structural properties: SQL injection is prevented STRUCTURALLY (the typechecker's List<DbParam> signature + the runtime's rusqlite::params_from_iter binding path together make string interpolation impossible — a literal `\"'; DROP TABLE users; --\"` placed in db_param_text survives as data); path confinement REUSES [io] root from the file-I/O surface (db_open is structurally as narrow as io_write_text); replay quarantine refuses db_execute regardless of SQL contents. The DbHandle returned by db_open is an opaque, refcounted language primitive — user code cannot construct or forge one. Calls from @deterministic agents are rejected at typecheck. Open/SQL/binding failures return honest Err values naming the cause instead of trapping. The tour uses `:memory:` so it runs offline; production programs configure persistent paths through corvid.toml's [io] root.",
        spec: "docs/reference/stdlib/db.md",
        roadmap: "Phase 33S3 executing SQLite surface",
        test: "crates/corvid-driver/tests/executing_sqlite_through_driver.rs + crates/corvid-runtime/src/db.rs DbHandleRegistry tests + crates/corvid-runtime/tests/replay_quarantine_corpus.rs replay_blocks_executing_db_* fixtures",
        non_scope: "SQLite only; the Postgres path remains envelope-only (declare a Postgres tool in user code). Path confinement reuses [io] root; no separate [db] allowlist.",
        source: r#"import "std:db" use db_open, db_execute, db_query, db_param_int, db_param_text

agent record_user(email: String) -> Result<Int, String>:
    handle = db_open(":memory:")?
    db_execute(handle, "CREATE TABLE users(id INTEGER PRIMARY KEY, email TEXT NOT NULL)", [])?
    db_execute(handle, "INSERT INTO users(id, email) VALUES (?, ?)", [db_param_int(1), db_param_text(email)])?
    rows = db_query(handle, "SELECT id FROM users WHERE email = ?", [db_param_text(email)])?
    return Ok(rows[0].rows_affected)
"#,
        try_this: None,
    },
    TourTopic {
        name: "http-client",
        title: "Declared HTTP Client",
        category: "Executing I/O",
        pitch: "Every HTTP request goes through a `connector` that declares how long it may take, which redirects it follows and how its failures are typed; omitting the timeout or the redirect policy is a compile error. A `hosts: allowed_hosts` connector takes the URL as a parameter and reaches any host the project's [http] allow permits, under an always-on structural SSRF block that refuses private, loopback and link-local addresses whatever the allowlist says. `on failure -> Unreachable` turns a refused URL, a timeout, a network error, an error status or a body that does not match the declared type into a typed Err value carrying the reason. A redirect never carries the credential to another host, the trace records every attempt without a header value or body text, and replay answers each call from the recording without touching the network.",
        spec: "docs/proposals/http-client.md",
        roadmap: "B05 complete HTTP client",
        test: "crates/corvid-driver/tests/connector_any_host.rs + connector_modes.rs + connector_json_bodies.rs + connector_responses.rs + crates/corvid-runtime/src/http.rs redirect, timeout and HttpEgressPolicy tests + crates/corvid-runtime/tests/replay_quarantine_corpus.rs connector fixtures",
        non_scope: "Enforces the declared timeout, redirect policy, SSRF block, allowlist and replay quarantine; it does not police what the program does with a response, resolve a hostname before the SSRF check, or run on the native target yet.",
        source: r#"effect http_read:
    cost: $0.0

type FetchError:
    | Unreachable(reason: String)

connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: allowed_hosts
    published: no
    modes: [real, replay]
    operation page(url: String) -> Result<Response<String>, FetchError> uses http_read:
        GET url
        response: text
        on failure -> Unreachable

agent status_of(url: String) -> Int uses http_read:
    return match page(url):
        Ok(answer) -> answer.status()
        Err(e) -> 0
"#,
        try_this: None,
    },
    TourTopic {
        name: "contract-closure",
        title: "The Backend Proves Its Own Contract, Or Refuses To Start",
        category: "The complete application runtime",
        pitch: "Corvid closes the gap every other backend framework leaves open: the running server can advertise a public interface it does not actually implement. Before `corvid serve` binds a listener it walks the Application Contract's public HTTP surface and asserts a runtime execution path exists for EVERY route it advertises. A route the contract describes but the runtime cannot yet serve is a startup error (`E5204 Contract not executable`) naming the offending route and the capability it needs — never a silent runtime 501. That mechanism carried the runtime to completion: route execution, `Stream<T>` (Server-Sent Events), `Upload<Format>` (multipart), `Page<Item>` (cursor envelope), and — as of the latest slice — authorization enforcement ALL serve today. The source below COMPILES and now SERVES: its `requires authenticated` route resolves the caller's session to a verified typed `actor` and enforces it before the handler runs (an unauthenticated request is a 401, never the body). Each capability was a startup error until it landed; none is faked.",
        spec: "docs/reference/inventions.md#the-complete-application-runtime",
        roadmap: "Phase 52 contract closure (52b) + authorization enforcement (52f)",
        test: "crates/corvid-driver/src/contract_closure.rs tests + crates/corvid-cli/tests/serve_smoke.rs::serve_enforces_a_requires_authenticated_route_instead_of_refusing_to_start",
        non_scope: "Closure asserts a runtime path EXISTS for every advertised element; it grew in lockstep with the runtime (each capability was turned on when its runtime path was built) and the interpreter tier is now complete. The refuse-to-start mechanism still guards any future capability (and the native tier); it does not itself implement the capabilities — it refuses to start until each lands, so the backend can never advertise more than it delivers.",
        source: r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")

type Classified:
    value: String

traces: none

server secure_api:
    timeout: 30s
    # This route COMPILES and SERVES: `corvid serve` resolves the
    # caller's session to a verified `actor` and enforces the policy
    # before the handler runs — an unauthenticated request is a 401,
    # never the classified body.
    route GET "/secret" -> json Classified requires authenticated:
        return Classified("classified")
"#,
        try_this: None,
    },
    TourTopic {
        name: "parallel-cancellation",
        title: "Cancel Fast — But Never Past a Point of No Return",
        category: "The complete application runtime",
        pitch: "A `parallel:` block runs its arms concurrently and fails fast: when one arm errors, the others are asked to stop. But Corvid adds the guarantee that makes concurrent effects safe — a branch PAST A NON-REVERSIBLE EFFECT BOUNDARY is never cancelled. The moment an arm dispatches an irreversible tool (a write, a POST — any effect whose composed row is `reversible: false`) it is shielded and runs to completion, even if a sibling has already failed; only arms that have done nothing irreversible are cancelled, and they stop at a tool-dispatch boundary BEFORE their next effect, so a cancelled arm never leaves a half-finished irreversible action behind. Cancellation is cooperative, not a preemptive abort, precisely so it can hold that line without a race. And because live cancellation is timing-dependent, every block records each arm's outcome + reversibility + dispatch boundary, and Substitute-mode replay REPRODUCES the exact run deterministically — a cancelled arm replays to its recorded boundary and stops, a shielded arm reaches its recorded terminal, and non-cancelling blocks replay byte-identically.",
        spec: "docs/reference/core-semantics.md (parallel.cancellation_reversibility)",
        roadmap: "Phase 52 effect-aware scheduling (52d)",
        test: "crates/corvid-vm/src/tests/parallel.rs (arm_past_irreversible_boundary_is_not_cancelled, replay_reproduces_a_recorded_cancellation, + adversarial cases)",
        non_scope: "Cancellation is cooperative at tool-dispatch boundaries (an arm in a tight pure loop is not preempted); reversibility comes from the composed effect row, so a tool is shielded exactly when it declares an irreversible effect.",
        source: r#"effect risky:
    cost: $0.0
    trust: autonomous
    reversible: false

tool commit_write() -> Bool uses risky
tool read_data() -> Bool

agent commit_arm() -> Bool:
    return commit_write()

agent read_arm() -> Bool:
    return read_data()

agent worker() -> Bool:
    parallel:
        # If a sibling fails first, this reversible read is cancelled
        # cleanly before its next effect.
        a = read_arm()
        # Once this commits its irreversible write it is SHIELDED — it
        # always runs to completion, and replay reproduces that exactly.
        b = commit_arm()
    return b
"#,
        try_this: None,
    },
    TourTopic {
        name: "route-authorization",
        title: "Authority Is Enforced Before The Handler Runs",
        category: "The complete application runtime",
        pitch: "A route can declare who may call it — `requires authenticated`, `requires role(\"admin\")`, `requires permission(\"refund:write\")`, chained with `and` — and `corvid serve` enforces it BEFORE your handler or any effect runs. On each request to a `requires` route the runtime resolves the session cookie to a verified typed `actor` (missing / forged / expired / revoked → 401), checks tenant membership, then role and permission (a role is set membership; a permission is the union of the permissions the actor's roles grant) → 403 if insufficient, and requires a CSRF double-submit on cookie-authenticated mutations. The `actor` your handler sees is ONLY ever the authenticated one — never anything the request supplies. Roles come only from where you declared them (an invitation, or `provisioning: default_role`), so a new user gets no authority unless you grant it, and a `requires role(\"typo\")` that names no declared role is a COMPILE error, not a route that silently always-denies. Every decision is a redacted `route.authz` audit event. This closed the last Contract Closure gap: the interpreter tier now enforces every authority the Application Contract advertises.",
        spec: "docs/reference/inventions.md#the-complete-application-runtime",
        roadmap: "Phase 52 authorization enforcement (52f)",
        test: "crates/corvid-runtime/tests/route_authz.rs (forged cookie, expired/revoked, cross-tenant, CSRF mismatch, authenticated-but-insufficient, permission-union) + crates/corvid-cli/tests/serve_smoke.rs::a_role_gated_route_allows_the_right_role_and_denies_others (live: admin 200, plain 403, anonymous 401)",
        non_scope: "The enforced tenant is the actor's own (route-path tenant scoping is a follow-up); durable approval-endpoint reviewer authentication is a follow-up. Role/permission requirements are AND (all must hold), read fresh per request so a revoked role denies at once.",
        source: r#"identity users:
    provider google
    provisioning:
        first_login: invited
        tenant: from_invitation
        default_role: member
    roles:
        admin: "refund:write, user:read"
        member: "user:read"

traces: none

server billing_api:
    timeout: 30s
    # Enforced before the handler runs: a caller without a session is
    # 401, one lacking `admin` (or `refund:write`) is 403. `actor` is the
    # verified caller — never anything the request supplies.
    route GET "/refunds" -> json String requires role("admin") and permission("refund:write"):
        return actor.id
"#,
        try_this: None,
    },
    TourTopic {
        name: "oauth-login",
        title: "OAuth Login That's Safe By Construction",
        category: "The complete application runtime",
        pitch: "Declare an `identity` block and `corvid serve` mounts the whole login surface for you — `/auth/{provider}/login`, `/callback`, `/logout`, `/session` — wired to Authorization Code + PKCE, a single-use signed state, an OIDC nonce, and JWKS signature verification, with a Secure/HttpOnly/SameSite session cookie. The invention is what the compiler forces you to decide FIRST: how an unknown, verified user becomes an account. There is NO silent default — an identity block that declares OAuth providers but does not state its first-login policy is a compile error (`E5210 First-login policy required`), so an enterprise app can never accidentally ship open registration. You choose `open` (public signup) or `invited` (only against a pre-existing invitation); `approval_required` won't compile until the runtime can execute it completely. Identity is ALWAYS established server-side and keyed on the provider's own authoritative id — `(issuer, subject)` from a verified ID token, or `(provider, user_id)` from a server-to-server userinfo fetch for OAuth2-only providers — never an email and never a claim the caller controls. A tenant comes from fixed config, a verified invitation, or an allowlisted issuer claim, never a bare token value. The source below COMPILES; omit the `provisioning:` block and it does not.",
        spec: "docs/reference/inventions.md#first-login-is-an-explicit-compile-time-decision",
        roadmap: "Phase 52 identity runtime (52e)",
        test: "crates/corvid-cli/src/serve_auth/routes.rs (callback_tests: open provisions+recognises, invited gate, reused-state / nonce-mismatch / tampered-token refused, userinfo login) + crates/corvid-cli/tests/serve_smoke.rs::serve_mounts_the_oauth_login_surface_and_redirects_to_the_provider + crates/corvid-abi/src/app_contract.rs identity_with_oauth_provider_but_no_provisioning_is_rejected",
        non_scope: "52e mounts the login/session ROUTES and provisions the actor; route-level enforcement of `requires authenticated|role|permission` policies (and durable `approval_required` provisioning) lands in a following slice. `approval_required` parses but is rejected until the runtime can execute it.",
        source: r#"identity users:
    provider google
    provider github
    provisioning:
        # No silent default: omit this block and the program does not
        # compile (E5210). `invited` provisions an unknown verified
        # subject only against a pre-existing invitation.
        first_login: invited
        tenant: from_invitation

public agent whoami(handle: String) -> String:
    return handle
"#,
        try_this: None,
    },
    TourTopic {
        name: "connectors",
        title: "Protocol-Typed Connectors",
        category: "The complete application runtime",
        pitch: "Declare an external API in source as a `connector` — base URL, credentials, reliability posture — and each `operation` is a callable tool with a declarative HTTP body. The inventions are what the language forces and what it composes. A credential is a `secret(...)` reference, never a literal (a bare-string credential is a parse error), and it is resolved at dispatch into a request header — it never enters the IR, a trace, or an error. A connector declares the execution `modes` it may run in (`mock`, `replay`, `real`) and the deployment picks one with `corvid run --mode`; there is NO default, so a program that reaches a real provider can never do so by silence — omitting `modes` is a compile error, and selecting a mode the connector doesn't allow refuses at startup. The SAME unchanged file runs three ways: `mock` evaluates the compiled `mock:` payload, `real` makes the HTTP request, and `replay` serves a recorded interaction and never falls through to a real call. Because an operation IS a tool, the whole moat composes: a `dangerous` operation still needs a prior `approve`, budgets/taint/provenance still apply, and `on status <code> -> Variant` turns an HTTP status into a typed `Result` error the compiler makes you handle. The source below COMPILES.",
        spec: "docs/reference/inventions.md#protocol-typed-connectors",
        roadmap: "Phase 52 connectors (52g)",
        test: "crates/corvid-driver/tests/connector_modes.rs (mock/real/replay + status->error + rate-limit + secret-never-in-trace) + crates/corvid-runtime/src/connectors.rs request-builder tests",
        non_scope: "The connector runtime does not make the provider honest; it enforces the Corvid-declared contract (modes, credentials, egress, typed errors, reliability) and quarantines a mismatched real response for the drift track.",
        source: r#"effect http_read:
    cost: 1.0

type Repo:
    name: String

type GithubError:
    | NotFound
    | RateLimited

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    retry: 3
    rate_limit: 60 per 60s
    circuit_breaker: 5
    modes: [mock, replay, real]
    operation get_repo(owner: String, repo: String) -> Result<Repo, GithubError> uses http_read:
        GET "/repos/{owner}/{repo}"
        on status 404 -> NotFound
        on status 429 -> RateLimited
        mock: Ok(Repo("corvid"))

agent fetch(owner: String, repo: String) -> Result<Repo, GithubError> uses http_read:
    return get_repo(owner, repo)
"#,
        try_this: None,
    },
    TourTopic {
        name: "verified-provider-protocols",
        title: "Verified Provider Protocols",
        category: "Durable integrations",
        pitch: "Some provider calls do not finish when the response arrives: you submit, and the work happens later. Everywhere else that means a hand-rolled poll loop whose timeout, retry, cancellation and crash behavior nobody checks. An `async:` block declares the temporal contract instead, and the compiler proves it: every status declared once, transition tables total, every state reaching a terminal, non-zero bounds, a non-mutating poll, and a mutating submit passing the `dangerous` approval boundary. The worst-case poll count multiplies the operation's cost, so a protocol cannot poll its way past a `@budget`. At runtime the intent is checkpointed BEFORE the submit leaves the process and the provider job id is bound only from the JSON-decoded response, so a crash cannot lose the work. Exactly-once needs the provider's help, so the source declares how to ask: idempotency: intent via header puts the intent key on the submit, and omitting it is a compile error — durability alone cannot cover the window where the provider accepted a request and the process died before recording it. The call returns only on a declared terminal state — the submit response is never mistaken for completion. Change the protocol while intents are in flight and `on_protocol_change` decides, because a submitted intent is a provider job Corvid cannot un-create.",
        spec: "docs/reference/inventions.md",
        roadmap: "Phase 52 verified provider protocols",
        test: "crates/corvid-driver/tests/protocol_lifecycle.rs",
        non_scope: "Does not validate that the provider's payload matches its declared shape once it arrives — live conformance and drift quarantine are separate. Does not choose the deadline or cadence for you; both are declared and checked, never defaulted. Does not validate the provider's payload SHAPE — only its declared status.",
        source: r#"effect http_write:
    cost: 1.0

type Job:
    id: String
    status: String

connector shipping:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.example.com"
    auth: bearer(secret("SHIPPING_TOKEN"))
    modes: [real]
    operation submit_shipment(order: String) -> Job dangerous uses http_write:
        POST "/shipments" body order
        async:
            statuses: [queued, processing, completed, failed]
            initial: queued
            terminal: [completed, failed]
            deadline: 600s
            deadline_target: failed
            idempotency: intent via header "Idempotency-Key"
            poll GET "/shipments/{id}"
            every: 30s
            cancel POST "/shipments/{id}/cancel"
            on_protocol_change: refuse
            state queued:
                on queued -> queued
                on processing -> processing
                on completed -> completed
                on failed -> failed
            state processing:
                on queued -> processing
                on processing -> processing
                on completed -> completed
                on failed -> failed

agent ship(order: String) -> Job uses http_write:
    approve SubmitShipment(order)
    return submit_shipment(order)
"#,
        try_this: None,
    },
    TourTopic {
        name: "agent-graph",
        title: "The Agent Graph, Drawn from the Code",
        category: "Verification",
        pitch: "`corvid graph app.cor` draws each entry point's steps from the compiled program: every tool, prompt, nested agent and `approve`, the paths of each branch and each loop's bound, with the worst-case cost of each step and where it is in the source. Dangerous tools are marked, and tools and prompts no entry point reaches are listed. It is the tree `@budget` checks, not a second description, so it cannot drift from the code and its numbers are the budget's. `--format mermaid` writes a flowchart for a pull request; `--format json` is the typed document an assistant or the dev console reads. Load this demo, then run `corvid graph` on the same source.",
        spec: "docs/reference/agent-graph.md",
        roadmap: "docs/backend-ai-roadmap.md",
        test: "crates/corvid-driver/tests/agent_graph.rs",
        non_scope: "A run's actual path is `corvid trace lineage`; the graph draws the given file's entry points and follows their calls into imported modules, but not an imported module's own entry points.",
        source: r#"effect lookup:
    cost: $0.00

effect model_call:
    cost: $0.02

effect payment:
    cost: $0.01

effect message:
    cost: $0.0002

tool lookup_order(id: String) -> Int uses lookup
tool issue_refund(id: String, amount: Int) -> String dangerous uses payment
tool notify(item: Int) -> String uses message
tool archive_order(id: String) -> String uses lookup

prompt escalate(amount: Int) -> String uses model_call:
    "Should we escalate a refund of {amount}?"

agent refund_bot(id: String, items: Int where between(1, 50)) -> String:
    amount = lookup_order(id)
    approve IssueRefund(id, amount)
    outcome = ""
    if amount > 100:
        outcome = escalate(amount)
    else:
        outcome = issue_refund(id, amount)
    for i in range(0, items):
        sent = notify(i)
    return outcome
"#,
        try_this: None,
    },
    TourTopic {
        name: "dynamic-fan-out",
        title: "Fan Out Over Any Number of Items, Within a Written Limit",
        category: "Agents",
        pitch: "`parallel for lead in leads, at most 8:` runs its body for every item, at most eight at a time, and gives the results as a `List` in the input's order, whatever order they finished in. The limit is written in the source: how hard to hit a provider and how fast to spend is a choice, so there is no default. The first failure, in input order, is the fan-out's, and no item starts after it. Under `@budget` the worst case is the most items times one item's, checked before the program runs, so a fan-out over a list of unknown length is refused in a budgeted agent. A replay serves each item its own recorded answers. Where `Promise.all` or `asyncio.gather` would start 5,000 model calls at once, this starts eight.",
        spec: "docs/proposals/dynamic-fan-out.md",
        roadmap: "docs/backend-ai-roadmap.md",
        test: "crates/corvid-vm/src/tests/fan_out.rs + crates/corvid-driver/tests/fan_out.rs + crates/corvid-codegen-cl/tests/parity/fan_out.rs",
        non_scope: "Runs on the interpreter and in a native binary; WebAssembly builds refuse it by name. The body is one expression, so an item's steps go in an agent.",
        source: r#"effect scoring:
    cost: $0.01

tool score(lead: String) -> Int uses scoring

agent score_all(leads: List<String>) -> List<Int>:
    return parallel for lead in leads, at most 8:
        score(lead)

@budget($0.10)
agent score_some(count: Int where between(1, 10)) -> List<Int>:
    return parallel for n in range(0, count), at most 4:
        score("lead " + n.to_string())
"#,
        try_this: None,
    },
    TourTopic {
        name: "compiler-questions",
        title: "Ask the Compiler, Not the Text",
        category: "Verification",
        pitch: "`corvid mcp serve` runs the compiler as a read-only Model Context Protocol server, so a coding assistant asks it instead of searching text. `check` gives diagnostics with codes and positions, `explain` what a code means, `actions` every action from the Application Contract, and `callers_of` every use of a declaration in every tier and module: the form and button that name an action, the agents and tests that call it, and its assistant exposure, each with the declaration that holds it and its line. Load this demo, then point an MCP client at `corvid mcp serve` and ask `callers_of` for `move_card`.",
        spec: "docs/proposals/compiler-questions-for-coding-ais.md",
        roadmap: "docs/backend-ai-roadmap.md",
        test: "crates/corvid-driver/tests/callers.rs",
        non_scope: "The server answers about source; it never writes a file, runs the program or calls a model.",
        source: r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours

type Column:
    | Todo
    | Done

type MoveCard:
    card: Int
    to: Column
    position: Int where between(0, 500)

action move_card(move: MoveCard, by: Caller) -> Int requires permission("board.edit"):
    assistants: allow "Move a card to another column."
    return move.position

action archive_card(card: Int, by: Caller) -> Int requires permission("board.edit"):
    return card

agent board_controls(card: Int) -> String:
    move = form_for(move_card, MoveCard(card, Done, 0), "Move")
    archive = button_for(archive_card, card, "Archive")
    return move + archive
"#,
        try_this: None,
    },
    TourTopic {
        name: "local-models",
        title: "Local Models With Checked Tensors",
        category: "AI-native ergonomics",
        pitch: "A model file runs in-process, with no Python and no network. `import model \"models/scorer.onnx\" as scorer effects: local_inference` opens the file when the program is checked and types the call from it, so a tensor of the wrong shape is a compile error. `Tensor<Float32, [batch, 8]>` names the element and the shape; `Tensor.float32(values, [1, 8])` builds one, naming the narrowing from Float. Each call is traced with the file's SHA-256, a `hash:` pin refuses a changed file, `@budget` charges the import's effects, and a replay answers without loading the model. A `tokenizer.json` imports the same way and gives `tok.encode(text)`, `tok.decode(ids)` and `tok.count(text)`, so a prompt's token count is known before a call; each is traced and replayed like a model call. A `.gguf` language model imports as a model prompts route to (`route: _ -> local_chat`), with its tokenizer and chat template read from the file, its context checked when the program is, and every answer traced and replayed like a hosted model's. This demo builds and reads a tensor; point an import at your own `.onnx`, `tokenizer.json` or `.gguf` file to use a model.",
        spec: "docs/reference/local-models.md",
        roadmap: "docs/backend-ai-roadmap.md",
        test: "crates/corvid-driver/tests/model_imports.rs",
        non_scope: "Two files giving a language model one name, native and WebAssembly calls, and model outputs whose names are not Corvid names are refused by name for now; no model is bundled or downloaded.",
        source: r#"agent features() -> List<Int>:
    grid = Tensor.float32([0.5, 1.5, 2.5, 3.5], [2, 2])
    return grid.shape()
"#,
        try_this: None,
    },
    TourTopic {
        name: "embeddings",
        title: "Embeddings That Know Their Model",
        category: "AI-native ergonomics",
        pitch: "An embedding only means something beside embeddings from the same model, so the type names the model: `Embedding<text_small>`. A model block pins the provider's exact model and its dimension (`embeds: 1536`), and `text_small.embed(text)` is a model call like a prompt: traced, replayed from its trace and charged to `@budget` by the model's declared effects. A table column of that type stores each vector with the identity of the model that made it. `Passage.nearest(p -> p.meaning, text_small.embed(question))` ranks rows by closeness inside the database, composing with `.where` and `.take`, and returns `Ranked<Passage>`: the row and its score, one `{item, score}` shape in every client, with the vector never sent to a page. Searching with another model's embedding is a compile error, even of the same dimension, and stored vectors another model made are refused by name rather than ranked as if comparable. A table of retrieved knowledge says so, `table Chunk grounded:`, and each result is then `Grounded`, with its row as the source, so a prompt can be required to cite it. `text.chunks(size)` splits a document into the pieces to embed. On PostgreSQL the column is pgvector's `vector(N)`, and `searched approximately` builds an HNSW index, written in source because it can change results at the margin. The tour declares a model, a table of passages, and the agents that store and search them; set `OPENAI_API_KEY` and `NOTES_DATABASE` to run them.",
        spec: "docs/reference/tables.md#search-by-meaning",
        roadmap: "docs/proposals/embedding-types.md",
        test: "crates/corvid-driver/tests/tables_grounded.rs + crates/corvid-driver/tests/embedding_types.rs + crates/corvid-driver/tests/embedding_calls.rs + crates/corvid-driver/tests/tables_embedding_columns.rs + crates/corvid-driver/tests/tables_nearest.rs + crates/corvid-driver/tests/ranked_type.rs + crates/corvid-driver/tests/text_chunks.rs",
        non_scope: "The interpreter only: native builds refuse embedding tables, `Ranked` and `TextChunk` by name. A live view of a search is refused until its design is reviewed; No model is bundled or downloaded.",
        source: r#"effect embedding_call:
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
"#,
        try_this: None,
    },
    TourTopic {
        name: "constrained-generation",
        title: "Malformed Output Cannot Happen",
        category: "AI-native ergonomics",
        pitch: "A prompt that returns a type, routed to a local model, can only answer a value of that type. Import a `.gguf` model (`import model \"models/chat.gguf\" as local_chat`) and add `route: _ -> local_chat` to the prompt below: at every step the model may only choose tokens that keep its answer a valid start of a `Review`'s JSON, and the answer ends when the value is complete. So it always parses and fits, with no repair attempt to pay for. The constraint is the reply schema hosted providers are sent, built once from the declared type; an `Int` is held to its 64 bits, a sum type to its variants, a `Decimal` to its pattern. A type the constraint cannot hold exactly is refused when the program is checked (`E0244`), never run unconstrained. Refinements such as `Int where it >= 1` are still checked when the answer is decoded, as for any model. This demo declares the type and the prompt; route it to your own `.gguf` file to run it.",
        spec: "docs/reference/local-models.md#answering-prompts-with-a-local-language-model",
        roadmap: "docs/backend-ai-roadmap.md",
        test: "crates/corvid-driver/tests/language_model_imports.rs",
        non_scope: "Local models only: hosted providers keep their own structured-output modes. Typed streams, and numeric ranges and string lengths in refinements, are not constrained; refinements are checked when decoded. No model is bundled or downloaded.",
        source: r#"type Tone:
    | Warm
    | Neutral
    | Harsh

type Review:
    summary: String
    stars: Int
    tone: Tone

prompt judge(text: String) -> Review:
    "Judge this review: {text}"
"#,
        try_this: None,
    },
    TourTopic {
        name: "speech-to-text",
        title: "Transcripts That Cannot Give Orders",
        category: "AI-native ergonomics",
        pitch: "Speech becomes text inside the program, with no Python, no network and no key. Import a Whisper model folder (`import model \"models/whisper-base\" as listen effects: local_inference`) and `for segment in listen.transcribe(note.audio):` yields each `Segment` as its 30-second window is decoded, so a page shows the words while the recording is still being read. A segment's `text` is `Tainted<String>`: a transcript is what someone said, and words spoken into a microphone cannot steer a prompt, a tool or an action until the source says `trusted(segment.text)`. The call is traced by the audio's hash, never the audio, and replays without the model; the contract lists `Segment`, so the generated clients and an assistant see the same shape, and a page labels it a machine transcript. This demo reads segments; route a recording through your own Whisper folder to make them.",
        spec: "docs/reference/local-models.md#transcribing-speech",
        roadmap: "docs/backend-ai-roadmap.md",
        test: "crates/corvid-driver/tests/speech_model_imports.rs",
        non_scope: "Translation, word-level timestamps and live microphone input are later steps; decoding is greedy, without Whisper's temperature fallback for hard audio; native and WebAssembly code refuse it. No model is bundled or downloaded.",
        source: r#"agent words(segments: List<Segment>) -> List<String>:
    said: List<String> = []
    for segment in segments:
        said.append(trusted(segment.text))
    return said
"#,
        try_this: None,
    },
    TourTopic {
        name: "every-kind-of-model",
        title: "Every Kind of Model, One Declaration",
        category: "AI-native ergonomics",
        pitch: "Text, speech, pictures, rankings and embeddings are all a `model` with a provider and a price, and every call to one is typed, costed, traced and replayed the same way. `narrator.speak(line)` answers audio held to the declared `speaks: mp3` and `voice:`, never a format or voice the provider picks; `painter.draw(idea)` answers an image held to `draws: png`, `size:` and `quality:`, the settings that set its price; `with provider_cache` lets Anthropic keep a prompt's fixed text, with cache reads and writes priced on their own, so a budget never under-counts a cached prompt's first call. `@budget($0.10)` adds every call's worst case at compile time, across all three kinds. A replay gives back the recorded audio and image without calling a provider. This demo declares the three models and one agent; run it with OpenAI and Anthropic keys.",
        spec: "docs/reference/local-models.md#speaking-with-a-hosted-model",
        roadmap: "docs/proposals/ai-breadth.md",
        test: "crates/corvid-driver/tests/speech_synthesis.rs + crates/corvid-driver/tests/image_generation.rs + crates/corvid-driver/tests/provider_cache.rs + crates/corvid-driver/tests/hosted_transcription.rs + crates/corvid-driver/tests/reranker_imports.rs",
        non_scope: "Hosted rerankers (Cohere, Voyage, Jina) wait on accounts the owner chooses; hosted transcription answers one OpenAI response whole; native builds speak and draw but refuse hosted transcription and reranking by name, and WebAssembly builds refuse all of them.",
        source: r#"effect speech_call:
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
"#,
        try_this: None,
    },
    TourTopic {
        name: "batch-requests",
        title: "Overnight AI Work, Paid For Once",
        category: "AI-native ergonomics",
        pitch: "Work that can wait goes to a provider's batch API at about half the price, in one word: `with batch` on a prompt. The prompt runs in a durable job, which records what it is about to submit, submits, and waits without holding a worker; each later run checks the batch, and the run that finds the answer carries on, with every model and tool call it already made served from the job's journal, so nothing is paid for or done twice. A job that stopped after submitting finds its batch by the custom id it submitted under rather than submitting again. The call is charged at the model's declared batch prices, by `@budget` and in the contract's cost bound alike. Outside a durable job, or to a provider with no batch API, it is refused by name, never sent as an ordinary call at the ordinary price. An action that can reach a batch prompt is a durable action: `corvid serve` answers it with a run receipt, keeps the run across restarts, rechecks the person's access before every run, and streams `queued`, `waiting` with the provider's counts, then the result. This demo declares the prices, the prompt and an overnight agent; run it with `corvid jobs enqueue sort_overnight` and an OpenAI or Anthropic key.",
        spec: "docs/book/11-prompts.md#batch-requests",
        roadmap: "docs/proposals/batch-requests.md + docs/proposals/durable-action-runs.md",
        test: "crates/corvid-driver/tests/batch_prompts.rs + crates/corvid-driver/tests/openai_batch.rs + crates/corvid-driver/tests/anthropic_batch.rs + crates/corvid-driver/tests/job_journal.rs + crates/corvid-cli/tests/serve_durable_runs.rs",
        non_scope: "The interpreter only: native and WebAssembly builds refuse a batch prompt by name. A batch prompt that calls functions, grouping calls into one provider batch, and Gemini's batch mode are later steps; how many durable runs work at once is one count for the program (`runs at once:`), not yet one per action.",
        source: r#"model fast:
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
"#,
        try_this: None,
    },
];

/// A change to a topic's program that the checker refuses, offered to a
/// visitor as one press: what the change is, the text it replaces, the
/// text it puts there, and words the checker's answer contains.
#[derive(Debug, Clone, Serialize)]
pub struct SuggestedEdit {
    /// What the change is, as a short instruction.
    pub says: &'static str,
    /// Text that occurs exactly once in the topic's source.
    pub find: &'static str,
    /// What replaces it.
    pub replace: &'static str,
    /// Words the checker's answer to the changed program contains.
    pub shows: &'static str,
}

/// The suggested edits, by topic name. A topic with none is not listed.
/// Each is said in a few words, as it is the text of a button: the six
/// topics a visitor meets first have two or three each.
pub const SUGGESTED_EDITS: &[(&str, &[SuggestedEdit])] = &[
    (
        "a-small-application",
        &[
            SuggestedEdit {
                says: "Use a column that does not exist",
                find: "Card.add(new.title, Planned)",
                replace: "Card.add(new.title, Finished)",
                shows: "Finished",
            },
            SuggestedEdit {
                says: "Return text for a number",
                find: "return plan_goal(body.goal)",
                replace: "return \"planned\"",
                shows: "Int",
            },
            SuggestedEdit {
                says: "Rename a field",
                find: "type NewCard:\n    title: String where len_between(1, 80)",
                replace: "type NewCard:\n    name: String where len_between(1, 80)",
                shows: "title",
            },
        ],
    ),
    (
        "tables",
        &[
            SuggestedEdit {
                says: "Rename a column",
                find: "    owner: String\n    title: String",
                replace: "    owner: String\n    name: String",
                shows: "title",
            },
            SuggestedEdit {
                says: "Filter by a column that is not there",
                find: "s.owner == owner",
                replace: "s.keeper == owner",
                shows: "keeper",
            },
            SuggestedEdit {
                says: "Forget a shelf may be missing",
                find: "        None -> \"there is no such shelf\"\n",
                replace: "",
                shows: "None",
            },
        ],
    ),
    (
        "shared-actions",
        &[
            SuggestedEdit {
                says: "Fill the form with a column that is not there",
                find: "MoveCard(card, Done, 0)",
                replace: "MoveCard(card, Archived, 0)",
                shows: "Archived",
            },
            SuggestedEdit {
                says: "Leave out who may call it",
                find: "-> Moved requires permission(\"board.edit\"):",
                replace: "-> Moved:",
                shows: "requires",
            },
            SuggestedEdit {
                says: "Ask for a permission no role grants",
                find: "-> Int requires permission(\"board.edit\"):",
                replace: "-> Int requires permission(\"board.admin\"):",
                shows: "board.admin",
            },
        ],
    ),
    (
        "calc",
        &[
            SuggestedEdit {
                says: "Return text for a number",
                find: "    return total / people",
                replace: "    return \"half\"",
                shows: "Int",
            },
            SuggestedEdit {
                says: "Order 500 of something",
                find: "return Order(sku, quantity)",
                replace: "return Order(sku, 500)",
                shows: "99",
            },
            SuggestedEdit {
                says: "Use a rule that is not yes or no",
                find: "where valid_sku else",
                replace: "where share else",
                shows: "share",
            },
        ],
    ),
    (
        "approve-gates",
        &[
            SuggestedEdit {
                says: "Remove the approval",
                find: "    approve IssueRefund(id)\n",
                replace: "",
                shows: "issue_refund",
            },
            SuggestedEdit {
                says: "Approve something else",
                find: "approve IssueRefund(id)",
                replace: "approve SendEmail(id)",
                shows: "issue_refund",
            },
        ],
    ),
    (
        "route-authorization",
        &[
            SuggestedEdit {
                says: "Ask for a role nobody has",
                find: "requires role(\"admin\")",
                replace: "requires role(\"owner\")",
                shows: "owner",
            },
            SuggestedEdit {
                says: "Ask for a permission no role grants",
                find: "permission(\"refund:write\")",
                replace: "permission(\"refund:delete\")",
                shows: "refund:delete",
            },
            SuggestedEdit {
                says: "Read the caller on a public route",
                find: " requires role(\"admin\") and permission(\"refund:write\"):",
                replace: ":",
                shows: "actor",
            },
        ],
    ),
];

/// The edits suggested for the topic `name`; none when it has none.
pub fn suggested_edits(name: &str) -> &'static [SuggestedEdit] {
    SUGGESTED_EDITS.iter().find(|(topic, _)| *topic == name).map_or(&[], |(_, edits)| *edits)
}

/// Look up a topic by its stable kebab-case `name`.
pub fn find_topic(name: &str) -> Option<&'static TourTopic> {
    TOPICS.iter().find(|topic| topic.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tour, and the playground that shows its topics, open on
    /// building an application: its surface, its tables, an action shared
    /// by people and assistants, and a pure calculation. Approval is one
    /// topic among the rest, not the first thing a visitor meets
    /// (market readiness, item 106).
    #[test]
    fn the_tour_opens_on_building_an_application() {
        let opening: Vec<&str> = TOPICS.iter().take(5).map(|topic| topic.name).collect();
        assert_eq!(opening, ["a-small-application", "application-surface", "tables", "shared-actions", "calc"]);
        assert!(TOPICS.iter().take(5).all(|topic| topic.category != "Safety at compile time"));
        // The first topic is one a newcomer can read top to bottom.
        assert!(TOPICS[0].source.lines().count() <= 45, "the opening program has grown past a screen");
        assert!(find_topic("approve-gates").is_some(), "the approval topic is still in the tour");
    }

    /// The tour's index page names topics in the tour's own order: it
    /// opens on the same five, every topic it names exists, and approval
    /// comes after building (market readiness, item 106).
    #[test]
    fn the_tour_index_page_opens_as_the_tour_does() {
        let page = include_str!("../../../docs/reference/inventions-tour.md");
        let named: Vec<&str> = page
            .lines()
            .filter_map(|line| line.trim().strip_prefix("corvid tour --topic "))
            .collect();
        for name in &named {
            assert!(find_topic(name).is_some(), "the page names `{name}`, which is not a tour topic");
        }
        let opening: Vec<&str> = TOPICS.iter().take(5).map(|topic| topic.name).collect();
        assert_eq!(named[..5], opening[..], "the page does not open as the tour does");
        let approval = named.iter().position(|name| *name == "approve-gates").expect("the page names the approval topic");
        assert!(approval >= 5, "the page names approval before building");
    }

    /// A suggested edit names text that is in its topic's program once,
    /// so pressing it changes exactly one place, and it changes something.
    #[test]
    fn every_suggested_edit_names_one_place_in_its_topic() {
        for (name, edits) in SUGGESTED_EDITS {
            let topic = find_topic(name).unwrap_or_else(|| panic!("edits are listed for `{name}`, which is not a topic"));
            assert!(!edits.is_empty(), "`{name}` is listed with no edits");
            for edit in *edits {
                assert_eq!(topic.source.matches(edit.find).count(), 1, "`{}` in `{name}`", edit.says);
                assert_ne!(edit.find, edit.replace, "`{}` changes nothing", edit.says);
            }
        }
        assert!(suggested_edits("no-such-topic").is_empty());
    }

    #[test]
    fn every_topic_has_its_own_name() {
        let mut names: Vec<&str> = TOPICS.iter().map(|topic| topic.name).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(names.len(), before, "two topics share a name");
    }
}
