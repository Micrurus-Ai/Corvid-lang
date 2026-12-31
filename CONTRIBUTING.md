# Contributing to Corvid

This document is for the people building Corvid. If this is your first change, the next section is all you need to start. The rest is how the project works day to day; read it when your change grows past a small fix.

---

## Your first contribution

**1. Pick an issue.** [Good first issues](https://github.com/Micrurus-Ai/Corvid-lang/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) are small and say which file to start in and which test to run. [Help wanted](https://github.com/Micrurus-Ai/Corvid-lang/issues?q=is%3Aissue+is%3Aopen+label%3A%22help+wanted%22) issues are larger. Say on the issue that you are taking it, so two people do not do the same work. Found something that is not listed? Open an issue first; it takes a minute and saves a wasted pull request.

**2. Set up.** You need Rust 1.94 or newer ([rustup](https://rustup.rs)) and a C toolchain to link with: Visual Studio Build Tools on Windows, `xcode-select --install` on macOS, `build-essential` on Debian or Ubuntu.

```sh
git clone https://github.com/Micrurus-Ai/Corvid-lang
cd Corvid-lang
cargo build -p corvid-cli            # the `corvid` command, at target/debug/corvid
```

The first build takes several minutes. Fork the repository on GitHub when you are ready to push.

**3. Run one test, not all of them.** The whole suite takes about forty minutes; CI runs it for you. Locally, run the tests next to your change:

```sh
cargo test -p corvid-types hint                      # unit tests of one crate whose name contains "hint"
cargo test -p corvid-cli --test serve_actions        # one file under crates/corvid-cli/tests/
cargo test -p corvid-cli --bin corvid urldecode      # unit tests inside the command itself
cargo test -p corvid-driver --test book_snippets_compile   # every example in the book and guides compiles
```

To try a program by hand: `target/debug/corvid check path/to/file.cor`, or `corvid run`, or `corvid serve`.

**4. Make the change.**
- A fix comes with a test that fails before it and passes after. An issue's "How to check your change" names the nearest existing test.
- Keep it to the issue. If you find something else that is wrong, open an issue for it.
- Messages a user reads say what happened and what to do next, in plain words.
- A change to how the language reads or behaves (new syntax, a changed rule) needs agreement on the issue before code. A bug fix, a clearer message or a docs fix does not.

**5. Open a pull request** from a branch named for what it does (`form-shows-required-fields`, not `fix-123`). Say what was wrong, what you changed, what you tested and what you did not. CI must pass; a maintainer reviews and merges.

You do not need to write a proposal or a dev-log entry for a small fix. A maintainer adds the log entry when it merges. Your commits stay in your own name.

Questions go on the issue you are working on, or in a [new one](https://github.com/Micrurus-Ai/Corvid-lang/issues/new/choose). How we treat each other is in the [code of conduct](CODE_OF_CONDUCT.md), and a security problem is reported privately, as [SECURITY.md](SECURITY.md) says.

---

## Professional naming

**Every new or renamed Corvid name must describe its purpose in terms a developer can understand on first reading.** This is a project-wide contribution requirement for people and automated contributors. It applies to frontend, backend, AI and tooling, across branches, directories, files, packages, examples, tests, language syntax, types, functions, variables, commands, configuration, documentation and interface labels.

- Use established Corvid vocabulary consistently. Name types for the concepts they represent and actions for the behavior they perform. Follow the casing and spelling conventions of the surrounding language or tool. Familiar terms such as HTML, HTTP and SVG are appropriate.
- Name a branch for the work it delivers, such as `frontend/semantic-html`. Name an example for what someone can build, such as `reading_list`. Name a test for the behavior it checks, such as `reordering_preserves_focus`.
- Keep task IDs, phase numbers and trial sequence numbers in tracking metadata. A ticket number alone, an internal codename, or a placeholder such as `phase22_demo`, `temp2` or `final_final` is grounds for revision. Numbers with domain meaning, official product names, protocol identifiers and externally required spellings retain their established forms.
- Review names before publishing a branch and before merging a change. If a reviewer needs the roadmap or the author's explanation to understand a project name, choose a clearer name. For an existing public name, preserve compatibility through the project's deprecation and migration process and update the learning files, references and examples together.

## Mission

**Let a developer build a whole application, interface, backend, database and AI, in one language a first-time reader can follow.**

Most AI products today are four codebases held together with glue: a frontend, a backend, a database layer and an AI library, each with its own types, its own validation and its own bugs where they meet. A change to one field is a change in four places, and the place that was missed is found by a user.

Corvid is one program and one compiler. A type, a table, a rule or an action is declared once, and the page, the API, the database and the model call all use that one declaration.

---

## Vision

**A general-purpose language that every kind of team chooses for hard, real applications: a small app in little code, and a large one at full scale with the same grammar, types and tools.**

Three things are what we want people to say about Corvid in ten years:

- **A person and an AI assistant use the application through the same typed actions.** An action is defined once, with its inputs, who may call it and how it is checked. The button, the endpoint and an assistant the author allows all use that definition. There is no separate agent API to build and keep in sync.
- **The application and the AI can see each other.** An assistant receives typed application state, not screenshots. People see what an assistant did, why, at what cost, and whether it can be undone. Nothing is shown to an AI unless the source says so.
- **A change in one place is checked everywhere.** Rename a column or change an action's input, and the compiler points at every screen, route and assistant call it breaks.

Effects, provenance, approval, replay and budgets are what make it safe to hand those shared actions to an assistant. They serve the goal; they are not the goal. Corvid is not a niche language for agent safety.

Anything developers build on the backend and AI side with Python or TypeScript and their libraries must be buildable in Corvid, through what is built in or through typed interop.

---

## Why we're building Corvid

**1. The glue is where applications break.**
The frontend's form allows what the backend refuses. The model returns a shape the code did not expect. The agent's tool takes an argument the action dropped last week. None of these is a hard bug; each lives in the gap between two codebases that cannot check each other. One compiler that sees every tier closes the gap.

**2. AI is a first-class citizen nowhere.**
Every language in wide use was designed before language models existed. In all of them AI is a library: prompts are strings, model outputs are untyped, cost and non-determinism are invisible. In Corvid a prompt is a typed function, its cost can be bounded before it runs, and a run can be replayed exactly.

**3. An assistant should use the application, not scrape it.**
Giving an AI a screenshot and a mouse is slow, costly and impossible to check. Giving it the same declared, permissioned, typed actions a person uses is none of those. That needs the language to know what the actions are.

**4. We will take the time to do it properly.**
Corvid is held to the most demanding user: exact semantics, checked arithmetic, failures that are values or loud errors, and nothing that works only in a demo. A claim of power, speed or safety ships with the test that shows it.

---

## Values

Five principles govern every decision. When you're uncertain, come back here.

### 1. Hard way, no shortcuts.

**This is the most important rule.** Every shortcut in the compiler is a shortcut in the safety promise of the language. A language that enforces discipline cannot be built sloppily.

Concrete applications:

- **No `.unwrap()` or `.expect()` outside tests.** If a value *can* be `None`, handle it. If it *cannot*, document why with a comment.
- **No silent `Type::Unknown` when we could infer the real type.** Use `Unknown` only as a deliberate "graceful degradation" choice, not because inference was hard.
- **No skipped tests.** If you added a feature, you added tests for it. If a test is hard to write, that's the test that proves the code actually works.
- **No premature transpilation.** Where we can compile natively, we compile natively. The bootstrapping Python transpiler was retired on 2026-11-25.
- **No "just this once" feature additions.** If it's worth doing, it deserves a written proposal and a dev-log entry. If it's not worth that, it's not worth doing.
- **No commits you don't understand.** Reading code from a collaborator, stop at the first line you can't explain to yourself. Ask. No rubber-stamp reviews.

If you're about to write something and you think "this will do for now" — **stop**. It won't. Do it properly the first time. That's the contract.

### 2. Honesty over hype.

When code doesn't work, say so. When a decision is uncertain, say so. When you don't know something, say so. The dev log should read like a truthful lab notebook, not a marketing blog. If we write "users will love this!" in a PR description, someone should push back.

### 3. Discipline over speed.

A written proposal before code. Dev-log entry after every session. Tests at every phase boundary. The cadence is non-negotiable. We've already watched other language projects die from "just skip the discussion this time." We don't.

### 4. Simplicity over cleverness.

If a function needs a comment to be understood, rewrite the function until it doesn't. If a type system needs a tutorial to use, simplify the type system. Rust lets us be very clever. That's a trap. Corvid's users should be able to read the compiler and understand it.

### 5. Readability over brevity.

For both Corvid code (what users write) and Rust code (what we write). Names are English words. Control flow is explicit. Comments explain *why*, not *what*. A file that fits on one screen is better than a file of the same features that compiles faster.

---

## How we work

### Phase-based development

Work happens in numbered phases. Every phase:

1. **Written scope.** Before any code, whoever drives the phase writes a short proposal in `docs/proposals/`: what it does, key concepts, the decisions and why each was made under the laws in [`AGENTS.md`](AGENTS.md), scope and success criteria. Decisions are made against those laws and recorded, not sent for approval; grammar shared with the frontend is agreed with frontend development first.

2. **Build it.** Tests go in during the build, not after.

3. **Phase boundary.** Tests green. Dev-log entry written. A one-paragraph summary in the pull request explains what changed and why.

4. **Next phase gets its own chat.** No chaining. No "while I'm here, let me also…" Phase creep is how language projects die.

See [`ROADMAP.md`](./ROADMAP.md) for the phase plan, [`dev-log/`](./dev-log/README.md) for entries since 2026-12-01 and [`dev-log.md`](./docs/archive/dev-log.md) for earlier ones.

### The dev log

One file per entry in [`dev-log/`](./dev-log/README.md), named `YYYY-MM-DD-short-name.md`, so entries from parallel work never conflict. (`docs/archive/dev-log.md` is the archive before 2026-12-01; do not add to it.) Every entry has:

- **What changed**: file paths and the shape of the change.
- **Decisions made**: the fork you hit, the options, the pick, the reason.
- **Scope calls**: what you deferred, why.
- **Test delta**: count before → count after, green.

If you worked and the log didn't get an entry, the work is incomplete.

### Communication between developers

- Every pull request passes CI before it merges. A volunteer's pull request is reviewed and merged by a maintainer.
- Reviews read for *correctness* first, *style* second. If the code is correct but ugly, comment and move on. If the code is wrong but pretty, block.
- Disagreements get resolved in the dev log, not in PR threads that disappear.

---

## Code rules

### Rust style

- **Edition 2021.** Rustfmt default. Clippy clean (we'll add a CI rule soon).
- **No `unsafe`** anywhere in the compiler or interpreter. The runtime may eventually need it for FFI, and that code will live in a clearly-named `unsafe/` module with extensive comments.
- **Error handling** is `Result<T, E>` with typed errors, not `anyhow::Error` inside crates. `anyhow` is fine at the CLI boundary only.
- **No `.clone()` out of laziness.** If you can take `&T` instead of `T`, do. If borrow-checker pain makes you want to clone, rethink the ownership first.
- **Public APIs are documented.** Every `pub fn`, `pub struct`, `pub enum` variant has a `///` doc comment explaining *what* and *why*. Private items document when the why is non-obvious.

### Error messages

Every `Error` type in the compiler carries:

- A **span** pointing at the offending source.
- A **message** describing what went wrong in one line.
- A **hint** suggesting how to fix it, whenever a fix is possible.

See `corvid-types/src/errors.rs` for the pattern. If you add a new error kind, give it a stable code (`E0xxx`) and update the rendering table in `corvid-driver/src/render.rs`.

### Tests

- Every phase ends with green tests.
- Unit tests live next to the code they test (`#[cfg(test)] mod tests { ... }`).
- End-to-end tests live in `tests/e2e/` and use real `.cor` fixtures.
- If a bug gets reported, the fix commits include a regression test.

Before a change merges, the whole suite must be green. CI runs it on every pull request; locally, run the tests next to your change.

A pull request runs the quick checks on every push: the workspace tests, check, lint and the documentation gates. The long checks (local models, ONNX Runtime, llama.cpp, tables on PostgreSQL, the Windows record/replay guard, platform parity, the demo gates, deploy manifests, the bit-identical rebuild and the release archive) show as skipped on a pull request. They run when the pull request enters the merge queue, before it reaches main, and a failure there takes it out of the queue. They also run on main and nightly.

### Invention shipping contract

Corvid-specific inventions must be public, runnable, and test-backed when they
ship. If a feature is important enough to make Corvid different from ordinary
languages and libraries, it is important enough to appear in the project front
door.

Every new invention ships with:

- A row in the at-a-glance table of `docs/reference/invention-catalog.md` and an
  entry below it, or an explicit update explaining why an existing entry already
  covers it.
- A `corvid tour --topic <name>` demo whose source compiles through the normal
  driver pipeline.
- A `docs/reference/inventions.md` proof-matrix row with shipped status, runnable command,
  test coverage, spec link, and explicit non-scope.
- A spec or reference-doc link that defines the behavior.
- Tests that validate the behavior named in the catalog entry.

No hidden inventions. No prose-only inventions. No launch claims without a
runnable command and a test path.

### Scope

What is planned, and in what order, is on the roadmaps: [`ROADMAP.md`](./ROADMAP.md) and the [backend and AI roadmap](./docs/backend-ai-roadmap.md). Before adding a new feature:

1. Is it on a roadmap? If yes, is it next in the order?
2. If it is not, write a proposal in [`docs/proposals/`](./docs/proposals/): the pain it removes, the design in a realistic program, the simpler alternatives considered, and what is out of scope.
3. The default answer is **no**. Scope discipline is the single most important factor in whether Corvid ships.

### Corvid source style

When we write `.cor` examples or stdlib:

- `snake_case` for values, functions, tools, agents.
- `PascalCase` for user-declared types.
- One declaration per logical group; leave blank lines between groups.
- Prompt bodies in triple-quoted strings when they span lines.

---

## Practical

### First-time setup

```bash
git clone https://github.com/Micrurus-Ai/Corvid-lang
cd Corvid-lang
cargo build --workspace
cargo test --workspace                 # the whole suite: about forty minutes; see "Your first contribution" for one test at a time
pip install -e './runtime/python[dev]' # only needed to work on the Python `@tool` package
```

### Run the offline demo

```bash
cargo run -p offline_refund_bot
```

### Document a language feature

Add a complete example to the relevant book chapter or guide. Use a `corvid` code fence for an ordinary program. Use `corvid interp` for a program that requires the interpreter, such as a typed Python import. The guide check runs both kinds through `corvid check`. In guarded book chapters, interpreter examples also go through IR lowering.

When a registry change affects the core semantics reference, run `corvid contract regen-doc docs/reference/core-semantics.md` from the project root with a CLI built from that revision. Run `cargo test --locked -p corvid-guarantees` to check the generated text against the registry.

### Run the test suite

```bash
cargo test --locked --workspace --no-fail-fast
cd runtime/python && python3 -m pytest
```

To run native/interpreter parity on its own, build the mock tool archive from the same checkout. The native programs link the Corvid runtime bundled in that archive. An older copy can produce unresolved runtime symbols before any comparison runs.

```sh
cargo build --locked -p corvid-native-runtime
cargo build --locked --release -p corvid-test-tools
cargo test --locked -p corvid-codegen-cl --test parity
```

The generated Swift and Kotlin SDKs are compiled and run by `crates/corvid-abi/tests/compiled_sdk_round_trip.rs` when `swiftc`, or `kotlinc` and the kotlinx-serialization core and json jars, are available: set `CORVID_SWIFTC`, `CORVID_KOTLINC` and `CORVID_KOTLIN_CLASSPATH`, or put the tools on `PATH`. Without them the tests report that they skipped.

The tests look for Cargo's output through the `corvid-test-paths` crate, so `CARGO_TARGET_DIR` and `build.target-dir` work as long as the build and the test run use the same setting.

A test that builds a server (`corvid build --target=server`) compiles a small Rust program. The tests that build one through `serve_support::built_server` compile them all in one folder, `generated-servers` inside Cargo's build directory, so the Rust libraries a server needs compile once and each later test compiles only its own program. A test that builds its server another way compiles those libraries again each time, unless `CORVID_SERVER_BUILD_CACHE` names a folder to share, as CI sets it: `CORVID_SERVER_BUILD_CACHE=$PWD/target/generated-servers cargo test -p corvid-cli --test native_routes`. Give a new test `built_server`.

### Git

- Branch off `main`. One pull request per piece of work.
- Commits: imperative subject lines; body explains *why* for non-trivial changes.
- Rebase, don't merge. Keep history linear.
- Squash merges by default. Preserve individual commits only when they're useful history.

### What to do when you're stuck

1. Re-read the relevant phase's dev-log entry.
2. Re-read the spec sections in `ARCHITECTURE.md`.
3. Write down what you're trying to do in one sentence. If you can't, the problem is that you don't know yet — step back and think.
4. Ask on the issue. Don't spin alone for more than a day.

### What to do when you disagree

Disagreements about design are good. Resolve them by:

1. Each side writes 3–5 sentences stating their position in the dev log.
2. The other responds.
3. If still unresolved after one round, the person driving the current phase decides, documents the decision, and we move on. Future phases can revisit.

Never block a PR for more than 24 hours on a disagreement without writing it up.

---

## Reminder

Every decision we make has exactly one question behind it:

> *If a 10-year-old user of Corvid — a founder who's betting her company on it — opens up the code and reads this, will she trust us?*

If yes, ship it. If no, fix it first. That's the job.
