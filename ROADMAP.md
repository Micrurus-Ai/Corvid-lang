# Corvid roadmap

Corvid is a language for building a whole application, interface, backend, database and AI, as one program. This page says what is being built, in what order, and what each version will bring.

**How to read it.** A version ships when its work is done and checked, not on a date, so there are no dates here. *Done* means built, tested and documented. *Now* is being worked on. *Planned* is decided but not started. Last updated 2026-12-15.

- [Where Corvid is today](#where-corvid-is-today)
- [Now: the launch](#now-the-launch)
- [Releases](#releases)
- [After 1.0](#after-10)
- [What Corvid will not do](#what-corvid-will-not-do)
- [How the roadmap is decided](#how-the-roadmap-is-decided)

## Where Corvid is today

The current release is **0.2.6** ([its notes](docs/releases/v0.2.6.md)). Corvid is before 1.0: the language can still change between releases, under [a written promise](docs/stability.md) of how much warning you get and what rewrites your code for you.

What you can build today, each with a test behind it:

- **A whole application in one file**: pages, an API, a database with migrations, and model calls.
- **One action for every caller**: a button, a JSON endpoint and an AI assistant you allow all use the same declared action.
- **Typed AI**: a prompt is a function that returns a typed value, with repair when a model answers in the wrong shape.
- **Replay and budgets**: a recorded run replays exactly without calling the model, and the compiler bounds what a function can spend.
- **Generated clients**: a typed TypeScript client, and typed models for Python, Swift and Kotlin.
- **Models**: Claude, OpenAI, Gemini, local models, and any server that speaks OpenAI's API.

[What works today](docs/reference/what-works-today.md) lists every area as *works*, *preview* or *not yet*. Where a program needs something that is not built, Corvid refuses and names it.

## Now: the launch

**The goal: a developer who arrives can build what they came to build.** The launch is not a date. It is a gate: outside developers build applications of their own choosing, from the public documentation, and succeed.

Corvid launches as one language for building AI applications end to end, growing toward general-purpose.

| Work | State |
| --- | --- |
| The eight features the launch shows, built end to end on the [task board](examples/project_board/): one file for the whole app, a model's answer as typed rows, one action for a button and an assistant, typed screen state for assistants, a rename caught in every layer, a first run with no key, and a playground with nothing to install | Done |
| Six applications built from the public documentation alone, each using different parts of the language, run by a test on every change | Done |
| The limits a developer meets in their first week, removed: a page's colours, checked links, a rule for blank text, two commands to a running board, real redirects, a readable `--help` | Done |
| The board checked with large and small models from three providers | Done |
| A release with all of the above | Done: 0.2.6, released 2026-12-19 after five AI testers each built an application of their own on it and none found a wrong result |
| Private testing: five developers who have never seen Corvid each build an application of their own choosing. The gate is that at least four finish | Next |
| A quiet public preview with about twenty invited developers | Planned |
| The announcement | Planned |

Not part of the launch: database tables in compiled builds, generics a program defines, comfortable multi-file modules, full clients for Python, Swift and Kotlin, and speed benchmarks. They are listed [below](#decided-and-not-yet-placed-in-a-release).

The detail is in the [launch plan](docs/launch/launch-plan.md); every open item is on the [market-readiness list](docs/launch/market-readiness.md).

## Releases

Each release has one theme. The lists are what the release is planned to bring; an item can move to a later release, and this page is changed when it does.

| Release | Theme | State |
| --- | --- | --- |
| **0.2** | The launch | Now |
| **0.3** | The foundations, finished in public | Planned |
| **0.4** | Agents at scale | Planned |
| **0.5** | The ecosystems | Planned |
| **0.6** | Machine learning and performance | Planned |
| **1.0** | The stability promise | Planned |

### 0.3: the foundations, finished in public

The remaining parts of what is mostly built, and agents reaching outside the application.

- **The standard library, completed**: JSON, text and encodings, cryptography, a full HTTP client, decimal money, durations and time zones.
- **Data and actions**: typed persistence, shared action declarations and what an assistant is allowed to do, finished; real-time connections.
- **When things fail**: recovery from model and tool failures, and work declared durable so it survives a restart.
- **Assistants**: screen state an assistant may read, declared in source; access for an agent outside the application to the actions its author offers.
- **Debugging**: one timeline across interface, backend, agent and model steps, with rewind; a production trace opened on a laptop.

### 0.4: agents at scale

Memory, retrieval, people in the loop, and learning from use.

- **Generation and cost**: checked generation; caching of model calls, rate limits and long-term memory.
- **Retrieval**: documents for retrieval, sources kept through synthesis and extraction, and evaluation of retrieval.
- **People in the loop**: approval and correction screens generated from declarations, with no interface code; typed handoffs between agents.
- **Learning from use**: feedback that becomes data, prompts improved from evaluations, a model registry and experiment tracking.
- **Data**: live shared state with a declared scope, only the fields that are used sent to a model, and personal data as a checked type.

### 0.5: the ecosystems

Python, npm, data formats and services, proved against real applications.

- **Interop**: Python on every target, npm packages on the server, and acceptance against the libraries people actually use.
- **Integration**: data formats, queues, caches and service integrations, GraphQL and gRPC.
- **Data work**: typed dataframes; knowledge and property graph indexes.
- **Proof**: performance under concurrent work, acceptance that what developers build with Python and TypeScript can be built in Corvid, and a path for converting an existing application.
- **Try it**: a browser playground that runs examples, not only checks them.

### 0.6: machine learning and performance

- **Numerics**: tensors with checked shapes, and automatic differentiation.
- **Model work**: declared placement of model work, computer vision, and training as durable work.
- **Under the hood**: a new code generation path for numeric code, structured concurrency at scale, and C and C++ headers.
- **Targets**: desktop and mobile for the same interface code.

### 1.0: the stability promise

Programs written for 1.0 keep compiling.

- A written compatibility policy, covering the language, the tools, stored data and interface code.
- Ownership-based memory management on every target.
- The design of type inference settled.

### Decided, and not yet placed in a release

These were left out of the launch on purpose. Each is on the [market-readiness list](docs/launch/market-readiness.md) and is placed in a release when its design is written.

- Database tables in compiled builds. Today a program that uses tables runs with `corvid run` and `corvid serve`.
- Comfortable programs of many files: modules that share types, effects and tools.
- Clients for Python, Swift and Kotlin with a method per route, as TypeScript has.
- Published speed benchmarks.
- The code-health work: formatting and lint checks in CI, documented `unsafe`, and shorter functions in the interpreter.

## After 1.0

Planned, and deliberately not on the path to 1.0:

- **Generics a program defines.** The largest single language change left. Its proposal is written before 1.0 so that nothing in 1.0 rules it out.
- **Distributed orchestration**: agent graphs across services, and merged traces from several of them.
- **Hot reload** for always-on services: runs in flight keep their version.
- **A time-travel debugger** with an interface for stepping backward, on top of the replay that exists.
- **Private package registries and binary packages.**
- **Editor extensions** beyond VS Code. The language server already works with any editor that speaks the protocol.
- **Running a whole agent in the browser playground**, with your own key.

## What Corvid will not do

- **Raw pointer arithmetic and manual allocators.** A narrow, marked escape for calling C is allowed; pointers throughout a program are not. Rust and Zig serve that need.
- **Class inheritance.** Types, methods and composition are the model.
- **Systems-level control of the kind Rust and C++ give.** Corvid aims to be fast enough that the program is rarely the bottleneck in software where a model call dominates.

What is *not* on this list: being a general-purpose language. Corvid is growing into one, and nothing above is designed in a way that rules it out.

## How the roadmap is decided

- **Every decision is judged on one question**: does it let a developer build a whole application more simply and more powerfully than any other language? The [project's rules](AGENTS.md) spell this out.
- **Nothing is claimed before it is built.** A feature appears in the README or the reference only with a test behind it.
- **A release is a gate, not a date.** Each needs its work done, the launch check passing, and the owner's word.
- **Depth before breadth.** After 0.2.6, no new area of features begins (a new kind of route, a new integration) while the gaps that people testing Corvid hit in the areas it already has are open. What the testers find sets the order. Work that deepens the language itself, such as generics, goes on. Decided 2026-12-18.
- **Requests change the order.** If Corvid stopped you from building something, [open an issue](https://github.com/Micrurus-Ai/Corvid-lang/issues/new/choose) and say what you were building. A real case moves an item more than a general wish.

**Where the work is tracked underneath this page:**

| What | Where |
| --- | --- |
| The launch, step by step | [Launch plan](docs/launch/launch-plan.md) |
| Every open item before and after launch | [Market-readiness list](docs/launch/market-readiness.md) |
| Backend and AI tasks | [Backend and AI roadmap](docs/backend-ai-roadmap.md) |
| Interface tasks | [Frontend roadmap](docs/frontend-roadmap.md) |
| Issues a contributor can pick up | [Good first issues](https://github.com/Micrurus-Ai/Corvid-lang/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) |
| What was built, entry by entry | [Build journal](dev-log/README.md) |
| The roadmap as it was kept until 2026-12-15: every phase and task since the start | [Detailed record](docs/roadmap/detailed-record.md) |
