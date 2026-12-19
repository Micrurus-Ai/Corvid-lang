# Working on Corvid: the rules

These rules apply to every piece of work in this repository, by every person and every AI agent. Where a rule can be checked by a machine, a test checks it; the rest are kept by convention and review.

**Two questions decide everything here.** Does this let a developer build a whole application more simply and more powerfully than any other language? And how can it benefit from Corvid having the interface, the backend and AI in one language? Every decision, large or small, is made by asking both.

This is the one copy. `CLAUDE.md` imports this file, so an agent that reads either reads these. To change a rule, change it here.

**If you are contributing a small fix for the first time,** start with [`CONTRIBUTING.md`](CONTRIBUTING.md), "Your first contribution". The rules below apply to you where your change touches them; you do not need to know them all to fix a message or a page.

## The rules in one page

1. **Judge every decision by what it lets a developer build:** does it let a developer build a whole application more simply and more powerfully than any other language? ([The goal](#the-goal))
2. **Base every decision on what all three tiers give you.** Ask each time: how can this benefit from Corvid having the interface, the backend and AI in one language? A feature designed for one tier alone throws away the advantage no other language has. ([Use all three tiers](#use-all-three-tiers-in-every-step))
3. **Hold every feature to the most demanding user.** Exact semantics, loud failures, proof with every claim. ([Built for the hardest work](#built-for-the-hardest-work-on-earth))
4. **Syntax is as simple as it can be.** A first-time reader understands it without the docs. ([Syntax](#syntax-as-simple-as-it-can-be))
5. **No shortcuts.** ([No shortcuts](#no-shortcuts))
6. **A consequential policy is declared in source, never defaulted.** ([No hidden defaults](#no-hidden-defaults-for-consequential-policy))
7. **One implementation of each piece of logic.** Search before you write a second. ([Single source of truth](#single-source-of-truth))
8. **A narrowed feature is a step, never the design.** It refuses what it cannot do yet, and its widening is scheduled. ([Narrowing is temporary](#narrowing-is-temporary))
9. **What you find weak, you make stronger.** ([Make what you find stronger](#make-what-you-find-stronger))
10. **One responsibility per file.** ([File responsibility](#one-responsibility-per-file))
11. **Something new ships with its proof,** in public, at the same time as the code. ([Shipping something new](#shipping-something-new))
12. **Decide by these rules, write it down, then build.** Ask the owner only for what is the owner's. ([How work proceeds](#how-work-proceeds))
13. **Two sessions build, each in its own area, and both push to `main`.** ([Two sessions](#two-sessions-build-and-both-push-to-main))
14. **Say what was tested and what was not.** ([Honest work](#say-what-was-tested-and-what-was-not))
15. **A fix comes with a test that fails before it and passes after.** ([A test with every fix](#a-fix-comes-with-its-test))
16. **Never commit or print a secret.** ([Secrets](#never-commit-or-print-a-secret))
17. **Nothing is claimed before it is built.** ([Claims](#nothing-is-claimed-before-it-is-built))
18. **What a user reads is plain.** ([Plain words](#what-a-user-reads-is-plain))
19. **Do not break what people built.** ([Stability](#do-not-break-what-people-built))
20. **What Corvid generates for a person is accessible by default.** ([Accessible by default](#accessible-by-default))
21. **A feature is done when it runs on the interpreter and in native code.** ([Both before done](#done-means-the-interpreter-and-native-code))
22. **Push only what you tested, and when `main` is red, fix it first.** ([Main stays green](#main-stays-green))
23. **Message the other session before touching its area or a shared file.** ([Two sessions](#two-sessions-build-and-both-push-to-main))
24. **Push before you step away**: finished work to `main`, unfinished work to a branch. ([Two sessions](#two-sessions-build-and-both-push-to-main))

## Contents

- **What we are building:** [1. The goal](#the-goal)
- **How to decide:** [2. The hardest work](#built-for-the-hardest-work-on-earth) · [3. All three tiers](#use-all-three-tiers-in-every-step) · [4. Syntax](#syntax-as-simple-as-it-can-be) · [5. No shortcuts](#no-shortcuts) · [6. No hidden defaults](#no-hidden-defaults-for-consequential-policy) · [7. Single source of truth](#single-source-of-truth) · [8. Narrowing is temporary](#narrowing-is-temporary)
- **How to build:** [9. Make what you find stronger](#make-what-you-find-stronger) · [10. One responsibility per file](#one-responsibility-per-file) · [11. Shipping something new](#shipping-something-new) · [Both before done](#done-means-the-interpreter-and-native-code) · [12. Naming](#naming) · [A test with every fix](#a-fix-comes-with-its-test) · [Secrets](#never-commit-or-print-a-secret) · [Claims](#nothing-is-claimed-before-it-is-built) · [Plain words](#what-a-user-reads-is-plain) · [Stability](#do-not-break-what-people-built) · [Accessible by default](#accessible-by-default) · [Honest work](#say-what-was-tested-and-what-was-not)
- **How work proceeds:** [Decide, then build](#decide-by-these-rules-then-build) · [Two sessions](#two-sessions-build-and-both-push-to-main) · [The roadmap and its order](#the-roadmap-and-its-order) · [Records](#records) · [Main stays green](#main-stays-green) · [Commits](#commits) · [What needs the owner](#what-needs-the-owner)
- [History of these rules](#history-of-these-rules)

**Words used here.** The *owner* is the project's owner, who sets these rules. A *slice* is one piece of work that ships on its own: built, tested, documented and merged. A *session* is one person or agent working at a time; several may work in parallel.

---

# What we are building

## The goal

**Every design decision is judged on making Corvid great, innovative, inventive, powerful, and easier than any other language available.**

**The goal.** Corvid is a general-purpose language for building an entire application, interface, backend and AI, in one language that a first-time reader can follow. A small app takes little code; a team can build a large AI application at full scale from day one with the same grammar, types and tools. Anything developers build on the backend and AI side with Python or TypeScript and their libraries must be buildable in Corvid, through built-in capability or typed interop.

**The defining advantage.** A person and an AI agent use the application through the **same typed actions**. An action is defined once (its inputs, who may call it, its validation and its conflict behavior), and the interface, the backend and an authorized assistant all use that one definition. There is no separate agent API, and the author chooses which actions an assistant can discover. Changing an action's input makes the compiler point at every affected interface, backend and agent caller.

**The organizing principle: the application and the AI can always see each other.** The compiler understands every screen, action, type, permission, effect and cost. So an assistant receives typed application state instead of screenshots, a coding AI can ask the compiler what calls what and what a change breaks, and an outside AI can use a deployed app's declared actions. In the other direction, people see what an agent did (which action, why, at what cost, and whether it can be undone), and developers see one timeline across interface, backend, agent and model steps. What an AI may see or call is always declared in source; nothing is exposed to an AI by default. The [platform plan](docs/proposals/corvid-platform-plan.md) applies this principle to the roadmap.

**Corvid is not a niche language for agent safety.** Effects, provenance, approval, replay and budgets are what make it safe to hand those shared actions to an agent. They serve the goal; they do not define it.

**How to apply**

1. **For commodity features** (strings, lists, maps, bindings), "inventive" means picking the best known semantics and removing every papercut other languages kept, not exotic syntax. Ease comes first, and coherence with the Python-flavored, effect-typed surface is what makes Corvid easiest. Precedents: `x = 42` bindings with an optional `x: Int = 42` annotation and no `let` keyword; `m[k] -> Option<V>` instead of a key error or a zero value; `split("")` traps with a hint; `Float` to `String` always shows the decimal point.
2. **The invention budget goes to what lets a developer build the whole application**: shared typed actions across interface, backend and agents first, then the guarantees that make agent access safe. Judge every proposal by what it lets a developer build. Every feature must **compose** with those guarantees. For example: cost analysis covers assignment-target index expressions so `@budget` stays sound; built-in methods are pure so replay stays deterministic; no method path may silently launder `Grounded<T>`.
3. **A safety choice that removes a failure mode counts as both "powerful" and "easier"**: checked arithmetic everywhere, a compile-time gate over a runtime surprise.
4. **Decide against these criteria and write it down.** Record the reasoning for each slice in its [`dev-log/`](dev-log/README.md) entry and on the list the work belongs to (see [The roadmap and its order](#the-roadmap-and-its-order)). No decision needs escalating for its own sake.

---

# How to decide

## Built for the hardest work on earth

**Every decision, every line of code and every piece of syntax must make Corvid the strongest and most powerful language there is: one that every kind of organization, from space and rocket companies to small teams, chooses to solve complicated problems and build powerful, complex applications.**

**How to apply**

1. **Hold every feature to the most demanding user.** Ask whether it would be trusted where failure is expensive: flight software, finance, medicine, infrastructure. That means exact semantics, checked arithmetic, deterministic replay, failures that are typed values or loud errors, and nothing that works only in a demo.
2. **It must work at full scale from day one.** The same grammar, types and tools serve a ten-line script and a large codebase owned by many teams. Check that a feature stays fast, verifiable and understandable with thousands of files, many authors and heavy concurrent load.
3. **Power comes from composition, not from size.** Prefer a few features that combine cleanly with effects, provenance, approval, replay and budgets over many special cases. Power and [simplicity](#syntax-as-simple-as-it-can-be) are never traded: the strongest version of a feature is also the easiest to read.
4. **Prove it.** A claim of power, speed or safety ships with a test, benchmark or runnable example that shows it (see [Shipping something new](#shipping-something-new)).
5. **No ceiling.** When a design would block a hard but real use (hard real-time limits, very large data, formal verification, embedded or offline targets), name the limit on the roadmap as planned work instead of designing it out.

## Use all three tiers in every step

**For every decision, line of code, task and step, work out how it can use the fact that Corvid has the backend, the interface and AI native in one language, and use that to make the work more efficient, more powerful and stronger.** A feature designed as if Corvid were only a backend language, only an interface language or only an AI language throws away the advantage no other language has.

**How to apply**

1. **Ask the three questions before designing.** What does the backend know here that the interface and AI could use? What could the interface give the person for free (forms, validation messages, conflict handling, progress)? What could an assistant do with it, safely, through declared actions? For a slice with design choices, write the answers in its proposal, even when the answer is "nothing yet, because…". A bug fix, security update or housekeeping change still asks the questions, but needs no written answers.
2. **One definition, every tier.** A type, validation, permission or error declared once must reach every tier from that one declaration, never a copy per tier (see [Single source of truth](#single-source-of-truth)). For example, a table's `where` refinement validates the interface's form, the backend write and the agent's tool call alike.
3. **Let the compiler see across tiers.** Prefer designs where the compiler can check a change in one tier against its users in the others: a renamed column, a changed action input or a new error variant points at every affected screen, route and agent call.
4. **Agents get typed state, not scraping.** When a feature produces data or actions, make it available to an authorized assistant as typed values and declared actions, with effects, approval, replay and budgets applied, and nothing exposed to an AI unless the source says so.
5. **Measure the gain.** When the cross-tier design is the point, show it: less code than the separate-stack equivalent, a mistake caught at compile time that a separate stack would ship, or fewer round trips.
6. **Coordinate across sessions.** When work in one tier creates something another tier should use, record it on that tier's list and tell whoever owns that tier, instead of waiting for it to be discovered.

## Syntax as simple as it can be

**Every piece of syntax is as simple, readable and understandable as it can possibly be.** Before adding or changing syntax, ask: *if Steve Jobs were shipping this, would he ship it like this?* If the answer is no, simplify until it is yes.

**How to apply**

1. **A first-time reader understands it without the docs.** Source reads like a plain description of what happens: `name: String renamed from title`, `retired legacy_note`, `Shelf.where(s -> s.owner == owner)`. Use plain words over symbols, abbreviations or jargon.
2. **Remove until it breaks.** Every keyword, punctuation mark and required part must earn its place. If the compiler can know something for certain, the source does not repeat it. A consequential policy is still written explicitly (see [No hidden defaults](#no-hidden-defaults-for-consequential-policy)): simple never means hiding a decision.
3. **One obvious way.** Do not add a second spelling for something the language can already say. A new form must replace or clearly beat the old one.
4. **The common case is the shortest.** What most programs write most often takes the least code; rarer needs may take more.
5. **Check it in context.** Write the new syntax in a realistic program next to existing code before settling it. If it looks foreign, noisy or needs a comment to explain, it is not done.
6. **Record the alternatives.** Say which simpler forms were considered and why the shipped form won, in the slice's proposal or [`dev-log/`](dev-log/README.md) entry.

## No shortcuts

**No shortcuts, anywhere.** This is the hardest rule to keep. When what was shipped conflicts with the specification, fix what was shipped; do not soften the specification to match it.

## No hidden defaults for consequential policy

**Behavior with a security, privacy, tenancy, cost or access consequence is never a silently hardcoded default.** When such a choice has more than one reasonable policy, the developer's source must declare it, and leaving it out is a compile error (or a refusal to start) that names the missing decision and its allowed values. It is never a default the author did not choose. The source is the forcing function: a program cannot back into a consequential posture by silence.

**The canonical case.** An `identity` block that declares OAuth providers must also declare `provisioning: first_login: open | invited`. Leaving it out is the error "First-login policy required", so an enterprise app can never *silently* become open-registration. The same shape as earlier precedents: an insecure session configuration is a compile error unless the source carries a loud `insecure_opt_out`; a route with a `requires` policy refuses to start until authorization is actually enforced; native code generation degrades loudly, never silently.

**How to apply**

1. **A consequential choice with several reasonable policies is declared in source, never inferred.** If picking one silently could surprise a security-conscious author (open or invited signup, permissive or strict CORS, redact or retain, cross-tenant or scoped), do not pick. Require the declaration.
2. **Omission is a compile error or a refusal to start** that names the decision and the allowed values. Not a warning, and not a default.
3. **Offer only policy values the runtime can execute completely today.** A value that is declared but not built is rejected with a clear error, never quietly degraded to a weaker behavior.
4. **Never derive a consequential identifier from an untrusted signal.** Tenancy, identity and authority come from fixed configuration, a verified artifact, or an explicitly configured and allowlisted mapping. They never come from a bare token, claim or header the caller controls: never assign a tenant from an arbitrary ID-token claim, and never merge accounts by email.

## Single source of truth

**Before writing any logic that mirrors behavior that already exists, search for the canonical implementation and reuse it. Do not hand-copy a mapping, projection, validation or resolution into a second place.**

Two copies of the "same" logic is a bug that ships silently: the copies drift, and one layer enforces something another layer never promised. It has bitten this repository more than once:

- `corvid serve` hand-copied the contract's map from upload format to media type instead of calling it. The copy left out audio and video and used the wrong default, so the runtime accepted media types the application contract told the interface's file picker to reject.
- The compiler's lowering step carried its own conversion from a written type to a checked type, separate from the checker's. The copy did not handle uploads and pages, so a check that every advertised route can run silently passed routes it should have refused.
- The adapter for servers that speak OpenAI's API carried its own copy of how a model's answer is read. When OpenAI's reading learned to read an answer written in parts, the copy would have gone on refusing one.

**How to apply.** Do this every time, not only for large features.

1. **Before implementing a mapping, table, format rule, validation or type derivation, search for an existing one** by the concept's name, a sample key or a representative value. Pairs across layers are where the risk is highest: contract and runtime, checker and lowering, checker and code generation, OpenAPI and `corvid serve`.
2. **If a canonical version exists, call it.** Make it `pub`, or lift it to a shared crate, sooner than copy it. One `pub` beats a second copy that drifts.
3. **If you truly must duplicate** (a dependency cycle blocks reuse, for example), say why in a code comment and add a test that asserts the two stay in sync, so the copies fail loudly the moment they diverge.
4. **When the shared thing changes, every consumer changes with it.** That is the point.

The question to ask before typing a `match` on strings or a lookup table: *does this already exist somewhere the contract, the checker or another tier relies on?* If unsure, search first.

## Narrowing is temporary

**A feature narrowed so it can ship safely (only some types, only one engine, only the interpreter) is a step, never the design.**

**How to apply**

1. **Say so where users read it.** The reference, guide or error message states the narrowing plainly and names what is still to come. It is never presented as the intended shape.
2. **Schedule the widening.** The slice that ships the narrowing adds a `- [ ]` item to widen it, at the front of its section of the list it belongs to, saying what stronger looks like.
3. **Narrow by refusing, never by degrading.** What is not supported yet is a compile error or a refusal to start that names it, never a silent fallback to weaker behavior (see [No hidden defaults](#no-hidden-defaults-for-consequential-policy)).
4. **A safety refusal is not a narrowing.** A refusal that removes a failure mode (secrets that cannot be printed, no hidden rounding, strict signature checks) is the design, and stays.

---

# How to build

## Make what you find stronger

**When you find a bug, a gap, or something weak or limited while working, improve it: make it stronger and more powerful, not merely patched.** Nothing weak is walked past.

**How to apply**

1. **Fix it properly.** Repair the cause, not the symptom, and hold the fix to the [hardest-work bar](#built-for-the-hardest-work-on-earth): a test that would have caught it, and the fix carried to every place the same weakness lives.
2. **Small and in reach: fix it now,** in its own commit on the current branch, before or after the slice's commit, named for what it fixes. A refactor commit stays a pure move (see [One responsibility per file](#one-responsibility-per-file)); the fix goes in a commit of its own.
3. **Too large for the current slice: put it on the list it belongs to,** as a `- [ ]` item saying what is weak, why it matters and what stronger looks like, and take it up as soon as the order allows. Where it blocks or misleads users, bring it forward and record why. Never leave it only in a conversation or a commit message.
4. **Say what you found.** Name it in the slice's [`dev-log/`](dev-log/README.md) entry and in your report to the owner, including what you strengthened and what you filed.
5. **A finding in someone else's area** is fixed there only after telling whoever owns it, or is filed for them, so two sessions never change the same thing at once.

## One responsibility per file

**Every source file holds exactly one responsibility.** Line count is a hint for where to look; it is not the rule. A 3,000-line file that does one thing cleanly is fine. A 400-line grab bag is not.

**A file fails the rule when any of these hold:**

1. It mixes unrelated top-level concepts (parsing and lexing; checking and lowering; dispatch and recording).
2. It has two or more public items representing unrelated domains.
3. It has two or more internal sections that share no state.

**Three things that still count as one responsibility:**

1. **Inline unit tests** (`#[cfg(test)] mod tests`) for the file's own concept. Extract them when they pass about 300 lines, or when they test a sibling module's concern.
2. **A type with its own methods and standard trait implementations**: `struct Foo`, `impl Foo`, `impl Clone for Foo`, `impl Drop for Foo` are "the Foo type". A trait implemented across many types gets a file per group of implementations.
3. **A facade module** that exists to compose its siblings: re-exports, a thin orchestrating struct and a small dispatcher are one concern, "the facade".

**When a file fails the rule**

- If you are already changing the file for a feature, split it on the same branch, as separate commits that come before the feature's commit.
- If your current work does not touch the file, file it on the [market-readiness list](docs/launch/market-readiness.md) under code health and move on. Do not refactor ahead of need.

**When splitting**

- **Write the plan first** (see [Decide, then build](#decide-by-these-rules-then-build)).
- **One commit per extraction,** so each move can be read and reverted on its own. Commit message: `refactor(<crate>): extract <responsibility> from <file>`, with a body naming which criterion failed and how the split resolves it.
- **No change in behavior in a refactor commit.** Move code, add `pub use` re-exports to keep the public API, and nothing else. A bug spotted on the way gets its own commit or branch.
- **`cargo check --workspace` after each commit.**
- **The full gate once over the batch, before it is pushed:** `cargo check --workspace`, the targeted tests (`cargo test -p <crate> --lib`), and `cargo run -q -p corvid-cli -- verify --corpus tests/corpus`, which must exit `1` only on the deliberate fixture under `tests/corpus/should_fail/`. If the gate fails, find the commit that broke it and fix that commit, never with a later one.

## Shipping something new

**Something new ships with its public proof at the same time as the code.** This applies to an *invention*: a capability of the language or runtime that is Corvid's own, the kind that would be named in the README, on the site or in launch material.

Before such a slice is complete, it includes:

- **A catalog entry**: a row in the at-a-glance table of the [feature catalog](docs/reference/invention-catalog.md) and an entry below it, or an explicit update saying why an existing entry already covers it.
- **A runnable tour**: a `corvid tour --topic <name>` demo whose source compiles through the normal pipeline.
- **A proof row**: a row in the [proof matrix](docs/reference/inventions.md) with its status, the command that runs it, its test coverage, a link to its specification, and what it does not cover.
- **A specification**: a spec or reference page that defines the behavior.
- **Tests** that hold the behavior the catalog entry names.

Do not ship a hidden invention. If a feature is important enough to make Corvid extraordinary, it is important enough to be discoverable, runnable and tested.

## Done means the interpreter and native code

**A feature is done when the same program runs it on the interpreter (`corvid run`, `corvid serve`, `corvid test`) and in native code (`corvid build`), with the same result.** Until then it is not marked done, on any list or in any report.

A language that runs a feature in one place and refuses it in the other makes a developer choose between the feature and shipping a built program. Corvid is one language: what it can do, it can do wherever it runs.

**How to apply**

1. **Build both halves together.** The interpreter's side and the native side are one piece of work, built one straight after the other, not one now and one filed for later. A pull request may carry one half, refusing by name on the other (see [Narrowing is temporary](#narrowing-is-temporary)); the next pull request from that session is the other half. A session does not start a new feature while one of its own has a half open.
   **Until both run,** the checklist item is not ticked, [what works today](docs/reference/what-works-today.md) says where the feature runs, and the report says "runs on the interpreter; native is open".
2. **One test, both places.** The proof is a test that runs the same program on the interpreter and as a built binary and compares what each gives: the value, the refusal, the trace. A feature with a test on one side only is not done.
3. **Design for both before building either.** The proposal says how native code will run the feature. A design only an interpreter could run is reworked before it is built, not after. Logic both need lives where both can call it (see [Single source of truth](#single-source-of-truth)): a built program does not carry the interpreter.
4. **Say who builds the second half.** When one session builds the interpreter's side and another the native side, the first opens the issue for the second and tells that session (see [Two sessions build, and both push to main](#two-sessions-build-and-both-push-to-main)). The feature is one piece of work with two halves, not two features, and it stays open with the session that began it until both run.
5. **A tool is not a feature.** What exists to work on programs and not to run in them (the REPL, the playground's checker, the formatter, `corvid test`'s own reporting) runs where it runs. The rule is about what a program can do.
6. **What was shipped before this rule** and runs in one place only is not un-shipped. Each such feature is on the list it belongs to as an open widening, and nothing new joins it as done.

## Naming

**Every new or renamed item communicates its purpose to a developer reading it for the first time.** Follow the [naming rule](CONTRIBUTING.md#professional-naming) for branches, code, documentation and examples, and apply it when reviewing a change before merge. Name a thing for what it delivers; keep task codes and phase numbers out of names.

## A fix comes with its test

**A fix comes with a test that fails before the fix and passes after.** A bug with no test comes back, and a fix with no test cannot be told from a change that happened to make the symptom go away.

**How to apply**

1. Write the test against the behavior that was wrong, and see it fail before you fix anything.
2. Put the test where the next change to that code will run it. Name it for the behavior it holds.
3. A change that cannot be tested (a page's appearance, a browser no session can drive) says so plainly under "not tested", and says who or what will be the proof.

## Never commit or print a secret

**A key, token or password never goes into the repository, a log, a test's output, a pull request or a message.**

**How to apply**

1. Secrets reach a program through the environment or a secret store: a repository secret for CI, an environment variable on a developer's machine.
2. A secret that was pasted somewhere it should not be is treated as leaked: say so at once and revoke it. Removing it from a file does not un-leak it.
3. Use a secret from memory or the environment for the one command that needs it. Do not write it to a file, even a temporary one.
4. Corvid's own surface follows the same rule: a value that holds a secret cannot be printed, logged or put in a trace.

## Nothing is claimed before it is built

**A sentence in the README, the documentation or anything shown to the public says only what runs today, and has a test behind it. A number has a measurement behind it.**

**How to apply**

1. A claim on the front page is listed with its test in [front-page claims](docs/launch/front-page-claims.md); the launch check fails when one has none. Hold every other public page to the same standard, checked by a machine or not.
2. What is not built is marked as not built, where a reader meets it: [what works today](docs/reference/what-works-today.md).
3. A measured number says how it was measured: how many runs, on what, on what date. One run is called one run.
4. When the truth turns out smaller than the sentence, change the sentence.

## What a user reads is plain

**A message says what happened and what to do next, in words a first-time user knows.** No task codes, no names of the project's own pieces of work, no jargon from inside the compiler.

**How to apply**

1. An error names the thing that is wrong, shows where, and, where the fix is known, gives the line to paste.
2. A refusal for something not built says that it is not built and what works instead.
3. Tests hold this for messages, command help and the error reference. A new kind of output that a user reads gets the same check.

## Do not break what people built

**A program that works on one release works on the next, or its author was warned and given a tool that moves it.** The promise is written in [what may change, and how you will be told](docs/stability.md); this rule is that every change keeps it.

**How to apply**

1. Old syntax, a renamed command or a renamed flag keeps working with a warning for the period that page gives, and `corvid upgrade` or `corvid fmt` rewrites it.
2. A change to what a correct program does is never silent: it has its own heading in the release notes.
3. An error code keeps its meaning. Data and traces written by an earlier release are read by every later one.
4. Before changing anything a user's program or data can depend on, read that page and say in the proposal which of its rules applies.

## Accessible by default

**What Corvid generates for a person to use works with a keyboard, with a screen reader and at readable contrast, without the developer writing anything for it.** Other stacks leave this to each developer. Corvid writes the page, so Corvid can guarantee it.

**How to apply**

1. A generated control can be reached and used from the keyboard, has a name a screen reader can say, and shows where focus is.
2. A change the page makes without a reload is announced, not only drawn.
3. Corvid's built-in look keeps text at readable contrast in light and dark.
4. A new piece of `std:ui`, or of anything else that emits a page, is checked for the three points above before it ships, and the check runs in a browser.

## Say what was tested and what was not

**Every report, pull request and dev-log entry says what was tested and what was not.** "Done" is never written for something that was not checked.

**How to apply**

1. State both, each time: what ran and passed, and what did not run, with why.
2. A check that was skipped is reported as skipped, not as passed.
3. A mistake of your own is reported the same way as anyone else's: what happened, what it affected, what was done about it.
4. When you are not sure, say what you are not sure of.

---

# How work proceeds

## Decide by these rules, then build

**Each session makes its own design decisions against the rules in this file and builds them, without sending proposals to the owner for approval.**

**How to apply**

1. **Write the scope down before the code.** For a new area of work or a slice with design choices, write the proposal in [`docs/proposals/`](docs/proposals/) first: the design in a realistic program, the alternatives considered and why the chosen one wins under these rules, the slices and what is out of scope. This applies to a refactor too: the plan for the split is written before any file moves. Then build it.
2. **Record each decision where the next reader looks.** The reasoning goes in the proposal and the slice's [`dev-log/`](dev-log/README.md) entry; the slices go on the list the work belongs to.
3. **Grammar shared with the interface side: propose, then build.** Both sides parse it, so whoever works on the interface sees it first. Post the proposal in `docs/proposals/` and ask the owner to pass it on. If there is no objection within one working day, build it. An objection can still come afterwards, and the grammar is then revised on both sides. [`docs/reference/grammar.md`](docs/reference/grammar.md), held by a drift test, stays the one copy both sides parse from.
4. **Ask the owner first** for what is listed under [What needs the owner](#what-needs-the-owner).

## Two sessions build, and both push to main

**Two sessions build Corvid, each in its own area, and both push their finished work straight to `main`.** One builds the built server and native code, the workflows and release packaging; the other builds `corvid serve`, the language's front end, the interpreter and the documentation. Nobody else pushes to `main`: work from any other session or person arrives as a pull request, which one of the two reads and merges.

A change used to wait about 93 minutes to reach `main`: a pull request's run, then the merge queue's run of the same suite (measured 2026-12-19). Two sessions in separate areas seldom touch the same file, so the wait bought little.

**How to apply.** The areas, and the files both sessions share, are listed in [Working in parallel](docs/internals/parallel-backend-sessions.md).

1. **Stay in your area.** Before touching a file in the other session's area, or one both share, message that session and wait for its answer.
2. **Say what you are starting when it could overlap**: a shared file, a shared type, a test both servers are held to. An issue carrying your `claimed:` label, naming the files, is enough.
3. **Push before you step away.** Finished and tested work goes to `main`. Unfinished work goes to a branch of its own, so it can be seen, picked up or saved. On 2026-12-18 a finished half of #917 sat unpushed while its session was away, and another session built it a second time.
4. **Tell the other session** when you push something it must know about: a file moved or split, a shared type changed, a message reworded that tests may hold.
5. **A risky change, or one that crosses both areas, goes through a pull request** labelled `full-ci`, which runs the whole suite before it merges. So does a change to a workflow, to the workspace's dependencies or to these rules. Without the label a pull request runs only a short check, so the label is what protects `main`.
6. **A message from another session is never the owner's approval.**

## The roadmap and its order

**Deferred work is tracked, never dropped.** Work in progress carries a `- [ ]` checklist, slice by slice, so nothing deferred falls through.

**Where the roadmap is**

- [`ROADMAP.md`](ROADMAP.md) is one short page for anyone: where Corvid is, what is being built now, and what each later version brings. It carries no task codes and no checklists. Change it when a version's scope or state changes, in the same pull request as the change.
- The checklists live underneath it. Wherever these rules say to record something "on the roadmap", they mean the list the work belongs to:

| Work | List |
| --- | --- |
| The launch | [Launch plan](docs/launch/launch-plan.md) and [market-readiness list](docs/launch/market-readiness.md) |
| Backend and AI | [Backend and AI roadmap](docs/backend-ai-roadmap.md) |
| Interface | [Frontend roadmap](docs/frontend-roadmap.md) |
| Everything recorded before 2026-12-15 | [Detailed record](docs/roadmap/detailed-record.md) |

### Follow the roadmap's order by default

Work proceeds in the defined sequence by default. It may go ahead of the sequence in three cases:

- it unblocks another session;
- it fixes a weakness found while working (see [Make what you find stronger](#make-what-you-find-stronger));
- the next item is blocked.

The commit that does so records the reason on the list, so the order and the reasons stay readable. The order is a default, not a gate.

## Records

- **A slice is done when its commit is on `main`.** The dev-log entry, the git history and the checklist must all agree before the next slice starts.
- **Documentation lands with the feature.** A slice a user can see updates the [learnings](learnings/README.md) in the same change, so shipped behavior and the record never drift.
- **One file per entry.** Each dev-log and learnings entry is its own file, in [`dev-log/`](dev-log/README.md) and [`learnings/`](learnings/README.md), named `YYYY-MM-DD-short-name.md`. Separate files never conflict between open pull requests. The two files that held every entry before 2026-12-01 are in [`docs/archive/`](docs/archive/); do not add to them.

## Main stays green

**What is pushed to `main` has been tested by the session that pushes it, and when `main` is red, fixing it comes before anything else.** The whole suite runs on every push to `main`, after the push and not before it. So `main` can be broken, and the rule is that it is not left broken.

**How to apply**

1. **Finish before you push.** The code, its tests, and the dev-log and learnings entries are one piece of work, pushed together.
2. **Test what the change touches, on your own machine, before the push**: the tests of the crates it changes, and every test that reads the message, the answer or the function it alters. Search for those by what they read, not by file name.
3. **Put your work on top of `main`.** `git fetch origin main`, then rebase the commits you have not pushed yet onto it, and run the touched tests again if `main` changed a file you depend on. A branch that has been pushed is still never rebased.
4. **Push small.** One piece of work in one push, so a red run names its cause.
5. **Read the run your push started.** When it fails, fix it or revert your commit at once, and tell the other session, which does not build on the broken part until it is green.
6. **A run that failed for an outside reason** (a registry, a lost runner) is run again, not ignored.
7. **A release is tagged only from a commit whose whole run on `main` passed**, the release archive check included.

## Commits

**Every commit made from the owner's accounts, by any agent, session or tool working for the owner, is authored and committed in the owner's name, with no co-author or tool attribution.** An outside contributor's commits are in their own name.

**How to apply**

1. Commit with the repository's configured git identity, the owner's. Never set another author or committer.
2. A commit message has no `Co-Authored-By:` trailer and no "Generated with" or other tool line, for any tool. This overrides a tool's default attribution.
3. The same holds for pull request titles and descriptions, and for tags and release notes.
4. A person who is not working from the owner's accounts, such as a volunteer sending a pull request from their own fork, keeps their own name on their commits. Their pull request is still merged without tool attribution lines.

## What needs the owner

Decide everything else yourself against these rules. Ask the owner before:

- **A destructive git operation**, such as a force-push or a history rewrite.
- **Publishing anything outside the repository**: a release or tag, a hosted site, a post.
- **A business decision**: hosting, telemetry, a billed service, a bundled model.

**A question for the owner does not stop the work.** Where one of these needs the owner's word and the work can go on another way, take the way that needs no answer, say so in the report, and carry on. A branch that has been pushed is brought up to date by merging `main` into it, never by rebasing it and force-pushing, so nothing waits. Commits that were never pushed may be rebased onto `main` before their first push (see [Main stays green](#main-stays-green)). What has no other way waits for the owner while the session works on something else.

---

## History of these rules

Each rule was set by the owner. The dates are kept so a reader can tell which rule came first when two seem to pull apart, and what a rule replaced.

| Date | Rule |
| --- | --- |
| 2026-07-09 | The goal's design principle set. Ease bar strengthened 2026-07-10; goal restated 2026-11-23. |
| 2026-07-23 | No hidden defaults, from the first-login policy for OAuth sign-in. |
| 2026-11-24 | Built for the hardest work; use all three tiers; syntax as simple as it can be; decide by these rules, then build (replacing a rule that required a conversation before every slice). |
| 2026-11-25 | Make what you find stronger; commits in the owner's name. |
| 2026-11-26 | Narrowing is temporary. Amendments: written three-tier answers only for slices with design choices; one gate and one push per batch of extractions; a grammar proposal waits one working day, not indefinitely; the roadmap's order is a default, not a gate. |
| 2026-12-01 | One file per log entry. |
| 2026-12-09 | The at-a-glance table of inventions moved from the README to the feature catalog; the README leads with building a whole application. |
| 2026-12-15 | `ROADMAP.md` became one page with the checklists underneath it; an outside contributor's commits are in their own name; this file rewritten for readers outside the project, with no rule changed; claim work before you start it; seven rules added that were practice and not yet written: a test with every fix, no secrets in the repository, nothing claimed before it is built, plain words for users, keep the stability promise, accessible by default, and say what was tested and what was not. |
| 2026-12-16 | A feature is done when it runs on the interpreter and in native code, held by one test that runs both; the two halves are built together, not one filed for later. |
| 2026-12-16 | A question for the owner does not stop the work: take the way that needs no answer; a pushed branch is brought up to date by a merge, never a rebase and force-push. |
| 2026-12-18 | A queued pull request is finished: nothing is pushed to it in the queue, `main` is merged in only for a real conflict, and it leaves the queue only for a defect, a failed check or a conflict. From the measured merge wait (#931). |
| 2026-12-18 | Name the files a claim will touch, and push before stepping away, even unfinished, after two sessions built the same half of #917 (from an outside review of how the sessions work). |
| 2026-12-19 | Two sessions build, each in its own area, and both push to `main`; `main` stays green: test before the push, fix a red `main` first, tag only from a green commit. This replaces claiming every piece of work on GitHub and the merge queue's rule (a queued pull request is finished), after a change was measured to wait about 93 minutes to reach `main`. Work from anyone else arrives as a pull request. In force from the release of 0.2.6. |
