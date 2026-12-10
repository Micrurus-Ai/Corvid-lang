# Market readiness

Set by the owner 2026-12-09, from a full review and test of Corvid at commit `ec3c232`. This page is the list. Work goes in the order of the parts. Each item under "Wrong results" and "Broken features and promises" is its own pull request with a regression test that fails before the fix and passes after. Each new feature has its own proposal in `docs/proposals/`, a dev-log entry, a roadmap line and a pull request. Where an item changes documented behaviour, the docs change in the same pull request.

The rename of `fn` to `calc`, the new lambdas and the calc features are a separate project: [pure functions as a headline feature](../proposals/pure-functions-as-a-headline.md). Nothing here repeats it; a task that depends on it says so in its proposal.

An item is ticked when its pull request has merged. A finding that turns out not to reproduce is ticked with what was checked.

## Part A: bugs and issues

### Wrong results (before anything else)

- [x] **1. An imported unit-variant pattern silently matches everything.** Fixed 2026-12-09 (#392): a capitalized name in a pattern is a variant or `E0328`, never a binding. It also happened inside one file, with a misspelled variant. In a module that imports a sum type, `Red ->` binds a catch-all name instead of testing the variant: no error, no warning, a wrong answer on both tiers.

  ```corvid
  # lib.cor
  public type Color:
      | Red
      | Blue
      | Shade(n: Int)
  public fn blue() -> Color:
      return Blue
  public fn shade(n: Int) -> Color:
      return Shade(n)
  ```

  ```corvid
  # main.cor
  import "./lib" use Color, shade, blue
  fn name(c: Color) -> String:
      return match c:
          Red -> "red"
          _ -> "other"
  agent main() -> String:
      return name(blue()) + "," + name(shade(4))
  ```

  Expected `other,other`; actual `red,red`. An imported type's variants must resolve in patterns, and a capitalized name that matches no variant must never bind silently: it is an error. Also check an unimported or misspelled variant name within one module.
- [x] **2. Imported variants carrying data cannot be built or matched.** Fixed 2026-12-09: a sum type imported with `use` brings its variants; a module imported whole gives them as `lib.Shade(3)`; both forms build and match on both tiers with exhaustiveness across files; and every compile of a file sees them (`check`, `run`, `build`, `serve`, `graph`, the editor, the REPL, the playground) ([proposal](../proposals/imported-sum-type-variants.md)). Left for the editor: hover and go-to-definition on an imported variant.
- [x] **3. `Color.Blue` passes the checker and neither tier runs it.** Fixed 2026-12-09: `Color.Blue` and `Color.Shade(3)` are `E0265`, saying to write `Blue` or `Shade(...)`; the one way to name a variant is on its own, wherever its type is in scope ([proposal](../proposals/imported-sum-type-variants.md)). Interpreter: "does not yet support: bare top-level declaration reference". Native: "cranelift error: field access requires a record". The checker must never accept what no backend runs. Decide and document one way to name an imported variant, working on every tier.
- [x] **4. `corvid test` hangs forever on `approve`.** Fixed 2026-12-09 (#395): a test or an eval starts with `approvals: approve all` or `approvals: deny all`, and one that reaches an `approve` with neither fails at once ([proposal](../proposals/test-approval-decisions.md)). A test that reaches an `approve` waits on stdin for y/N; with no terminal it shows nothing and never ends, so CI hangs. A test declares its decision (for example `approvals: approve all` / `deny all`, or a mock approver), and a non-interactive run fails fast with a clear message.

### Broken features and promises

- [x] **5. The flagship demos need real Google credentials.** Fixed 2026-12-09: `corvid serve --dev-sign-in` serves a local sign-in page in place of a provider with no credentials, with the session a real sign-in gives; refused off this computer, never on by default, nothing stored ([proposal](../proposals/local-development-sign-in.md)). `corvid serve` refuses a program with an `identity` block until `CORVID_OAUTH_GOOGLE_CLIENT_ID` is set, which blocks the README's main example (`examples/project_board`), every approval route and every assistant (MCP) feature in local development. Add a built-in local development sign-in (pick a user and role on a local page), available only in dev mode and refused in production builds.
- [ ] **5a. Finish the local sign-in.** Found 2026-12-09 while building item 5. The `corvid dev` console's sign-in buttons still point at the provider; with `--dev-sign-in` they should open `/auth/dev`. Add a server test for the `from_claim` and `from_invitation` tenant forms, a browser check of the page, and an end-to-end approval reviewed by a second development user.
- [x] **6. `corvid verify --corpus` fails on any project of several modules.** Fixed 2026-12-09: the verifier compiles through the pipeline `corvid check` uses (imports, `corvid.toml`, the checker's effect registry), skips files with no agent as modules, and prints compile errors in words. It checks each file without resolving imports. It also reported an agent's `@budget` as unbounded where `corvid check` accepted it, and prints raw Rust debug structs. Resolve imports as `corvid check` does, and print readable errors.
- [x] **7. File I/O fails silently under `corvid test`.** Fixed 2026-12-09: tests and evals were built without the project's file root; `corvid run`, `act`, `test` and `eval` now install the project's policies through one function. Tests are not sandboxed. The refusal's text shows in a test report once item 14 lands. `io_write_text` / `io_read_text` work under `corvid run` and return an error in tests, with no file written and nothing explaining why. If tests sandbox the filesystem, document it and say so in the failure; otherwise fix it.
- [x] **8. Grounded values can be laundered by concatenation.** Fixed 2026-12-09: an operator's result is grounded only when every operand is grounded or a literal written in the program ([proposal](../proposals/grounded-only-from-sourced-operands.md)). Model text, a parameter or an `Uncertain` value joined to a grounded one gives a plain value; returning it as grounded is `E0267`, and `@grounded_pure` refuses the operator. The example below still compiles: its second operand is a literal, the program's own text, which the owner decided on 2026-12-09 keeps the result grounded. The claim is worded to match: the compiler refuses to present model output or user input with no source as grounded. Open, filed below as item 8a: built-in methods.

  ```corvid
  effect retrieval:
      data: grounded
  tool fetch(id: String) -> Grounded<String> uses retrieval
  agent go(id: String) -> Grounded<String>:
      doc = fetch(id)
      return doc + " Also, refunds are unlimited for everyone."
  ```

  This compiles, even with `@grounded_pure`. The README says "the compiler refuses to present an unsourced value as grounded". Either concatenation with an unsourced value gives a non-grounded result (or needs an explicit marker), or the README claim is narrowed to what is enforced.
- [ ] **8a. A built-in method lets an unsourced argument into a grounded value.** Found 2026-12-09 while fixing item 8. A method's result is grounded when its receiver or any argument is, so `doc.replace("limited", note)` and `parts.join(note)` are grounded with `note` unsourced. Apply the operator rule to arguments that become part of the result, and not to ones that only select (`items.get(i)`); it needs a decision per method. A name bound only to literals (`head = "Summary: "`, then `head + doc`) should also count as written in the program, as the literal does: today it must be written in place, which the tour's own demo tripped over.
- [x] **9. Type aliases are not fully transparent.** Fixed 2026-12-09: a refinement on a field or parameter whose type is an alias is held to the alias's target, through chains and imports. `type Cents = Int` then `amount: Cents where between(0, 100)` is refused ("requires an Int field, but the field is Cents"). The docs say an alias is the type everywhere.
- [ ] **10a. Finish mocks of imported declarations.** Found 2026-12-09 while fixing item 10. A module imported whole (`import "./ai" as ai`) has no way to name a mock target: `mock ai.lookup(...)` needs a grammar change. The refusal for a target that cannot be mocked reads "cannot call a value of type mock target"; say what a mock can replace.
- [x] **10. Mocks work only in the declaring module.** Fixed 2026-12-09: a test file mocks a tool or prompt it imported with `use`, held to the imported signature, and the mock answers calls made inside the module too. A mock applies to the tests of the file that declares it, by decision. A `mock` in `main.cor` for a tool or prompt imported from `ai.cor` fails ("cannot call a value of type mock target"), and mocks in `ai.cor` do not apply to tests in `main.cor`. Allow mocking imported tools and prompts from a test module.
- [x] **11. Streaming prompts cannot be mocked.** A mock for `prompt review(x: String) -> Stream<Finding>` cannot `yield` ("yield is only allowed inside agent bodies"). Done 2026-12-09: a mock that returns a `Stream` yields its items, and its body runs as the stream's producer, as a streaming agent's does.
- [ ] **12. Native builds refuse real apps without saying why.** Half done 2026-12-09: a refusal names the method, the agent and the line (the line for a program of one file). Open: native parity for common builtins and the `Caller` parameter; and record each compiled agent's source file, so the line is given with imports and for statements. The server app was refused with "program calls a builtin method on Int, which native code does not run yet", naming neither the method nor the line. Name both. Track native parity for common builtins and the `Caller` parameter.
- [x] **13. Native runtime errors give no cause or location.** Fixed 2026-12-09: a compiled program prints the cause in the interpreter's words and the line ("integer overflow, at line 5"). The line is given for the program's main file; line starts for imported modules are filed with item 12's open half. Overflow in a native binary prints "integer overflow, division by zero, or index out of bounds" with no line; the interpreter points at the line. Report the actual cause and the source location.

### Found by the dry run of the outsider brief

Found 2026-12-10 building the [outsider test](outsider-test.md)'s help desk from the public docs ([notes](outsider-test/dry-run-2026-12-10.md)). The first three stop a newcomer and come before anything else open.

- [x] **58. A missing table is found on the first request, as a generic 500.** `corvid serve` starts, and a handler that touches an unmigrated table fails with "the request handler failed". Stronger: `corvid serve` checks at startup that every declared table exists and refuses to start, naming each one and the commands that create it. *Done: it asks each database before it listens and refuses with each missing table, its database and the commands. A database that cannot be reached is a warning, not a refusal. Still open as 58a.*
- [ ] **58a. A table whose stored columns are behind its declaration is still found on the first request.** The start check asks only whether each table exists. Stronger: `corvid serve` compares each stored table with its declaration, as `corvid migrate plan` does against the migration history, and refuses to start when a migration is still to be planned or applied, naming the table and the difference.
- [x] **59. `corvid migrate plan` needs the source file inside a project.** Fixed 2026-12-10: it reads the project's program, as `check`, `run` and `test` do, so the missing-table message's commands work as written. `corvid check`, `run` and `test` find it; `migrate plan` fails with "required arguments were not provided", and the missing-table message tells the reader to run it bare. Stronger: every `migrate` command finds the project's program as the other commands do.
- [x] **60. `corvid migrate up` with no arguments migrates another database and reports success.** Fixed 2026-12-10: inside a project whose program declares a database, `status`, `up` and `down` run against it. A program with no `database` block keeps `target/corvid.sqlite`, by name. It uses `target/corvid.sqlite`, finds no migrations and exits 0, while the program's database stays empty. Stronger: inside a project it migrates the program's declared databases; with no program and no database named it refuses and says what to pass. A database is never chosen silently.
- [x] **61. `corvid migrate up` does not say what it did.** After applying a migration it prints `applied_count: 0`, `pending_count: 1` and `status:pending`. Stronger: a first line a person can read ("applied 1 migration to desk.sqlite: 001_create_ticket.sql"), with the fields kept for tools. *Done for `up` and `status`, on SQLite and Postgres: the sentence comes first, and the fields now describe the database as the command left it. `down` is 61a.*
- [ ] **61a. `corvid migrate down` prints only fields.** It says `rollback: 001_create_ticket.sql` and `mutation_intent: rollback_latest`, never a sentence. Stronger: the same first line as `up` ("rolled back 001_create_ticket.sql on desk.sqlite", "nothing to roll back"), from the same code on both engines.
- [ ] **62. A refused value is worded for a program.** An empty name gives "form param `customer`: `` is not a value len_between(1, 80)". Stronger: a sentence for a person ("customer must be 1 to 80 characters"), and the author's own with `else` on a range, which calc refinements slice 2 adds.
- [x] **63. The book has no chapter on tables.** The README's first example declares one; the book it sends the reader to explains them nowhere. Stronger: a chapter on databases, tables and migrations, on the path from the quickstart. *Done: `docs/book/20-tables.md`, linked from the quickstart, with its program compiled by the book's snippet test.*
- [x] **64. A parse error names words by the parser's own names, and one mistake becomes many errors.** A role named `agent` gave "unexpected token `KwAgent`, expected an identifier" and five false errors after it. *Done: a token is named as the source spells it ("found the keyword `agent`, expected a name; `agent` is a word of the language, so choose another"), a broken declaration is skipped by its indentation, and a bad role keeps the rest of its `identity` block.*
- [ ] **65. The book teaches approval only for a tool.** Approval of the program's own write behind a route needs an `identity` block, `requires authenticated`, `@approval(...)` and `corvid serve --dev-sign-in`, and the book shows none of them together. Stronger: the approval chapter ends with that route, run locally with two signed-in people, and says what each `@approval` value is for.
- [ ] **66. The approver has no page.** `corvid serve` lists `POST /__approvals/<id>/approve`; a person with a browser must use `curl` with a cookie and a CSRF token. Stronger: a page of pending approvals for whoever may decide them, with what was asked, by whom, and Approve and Deny, served with the app and named in the start-up list.
- [ ] **67. The error asking for an `identity` block shows none.** E0704 says to add one "declaring the sign-in providers". Stronger: the help shows the smallest block that compiles and names `corvid serve --dev-sign-in` for trying it.

### Developer experience

- [x] **14. Failed asserts never show values.** Fixed 2026-12-09: a failed comparison (`==`, `!=`, `<`, `<=`, `>`, `>=`) prints both sides, and each failure quotes its own line (`Failed: assert b == 7`), so a test with several says which one failed. The quoting was already done by `label_from_source` in the driver; the list had it as open, and a test now holds it. `assert a == b` prints only "assertion evaluated to false". Show both sides.
- [x] **15. No blank forms.** Fixed 2026-12-09: `form_for(target, label)` draws the form from the target's input record with nothing filled in ([proposal](../proposals/blank-forms.md)). Open: 15a and 15b. `form_for` needs an initial record and a refined field cannot take an empty value, so forms open prefilled ("Your name"). Add an empty form or placeholders.
- [ ] **15a. A form does not tell the browser a field's refinement.** `where len_between(1, 80)` and `where between(1, 13)` are checked by the server only, so a mistake costs a round trip. Stronger: `required`, `minlength`, `maxlength`, `min` and `max` on the control, from the one refinement, on blank and filled forms.
- [ ] **15b. A blank form refuses an imported record.** A record, or a field's type, imported from another module is refused by name. Stronger: drawn like any other, once a running form can look up another module's types.
- [x] **16. The recorded-answer format is undocumented.** Fixed 2026-12-09: the [recorded answers reference](../reference/recorded-answers.md) gives the file format and how each type is written, and a missing answer now shows the exact question and a line to paste, shaped by the prompt's return type. A sum type is written `{"tag":"variant","type":"Priority","variant":"Urgent","fields":[]}`, discoverable only from compiler tests. Document it, and have the "no recorded answer" error print the exact question and a template line to paste.
- [x] **17. Recorded answers load only at startup.** Fixed 2026-12-09: a prompt's answers file is read again whenever it has changed, in every command, so no mode is needed. `corvid serve` needs a restart after adding answers. Reload on change in dev mode.
- [x] **18. A failed HTML form gets a JSON 500.** Fixed 2026-12-09: under `corvid serve`, a request that lists `text/html` gets any route's failure as a page with the same status and words and a link back. A built server is 18a. When the request accepts `text/html`, return a readable error page.
- [ ] **18a. A built server answers a browser's failed request with JSON.** `corvid build`'s server has no failure page, so a form that fails shows raw JSON there. Stronger: the same page from the same renderer, held to `corvid serve`'s by the native route parity test.
- [x] **19. Misleading error.** Fixed 2026-12-09: `lib.Red` is the variant, in expressions and patterns; a variant of a private type names the type as what is private. `lib.Red` on a public type's variant says "is private; mark it public", which cannot fix it. Point to the correct form.
- [x] **20. `return` is not allowed inside a match arm, and a test body allows assignments only before the first assert.** Fixed 2026-12-09 by explaining the rule: each is refused once, with what to write instead (`E0058`, `E0059`, `E0060`), and the lines after are no longer reported as errors. Allowing them is 20a and 20b. Allow both, or explain the rule in the error.
- [ ] **20a. A match arm cannot hold statements.** An arm is one expression, so branching logic that needs a few lines has to move into a helper. Stronger: an arm may be an indented block whose last expression is its value, with `return` leaving the enclosing agent, on both tiers. It changes grammar, checking and lowering, so it needs a proposal.
- [ ] **20b. A test cannot set something up between two assertions.** A test's body is its setup followed by its assertions, kept as two lists. Stronger: setup and assertions in the order written, each assertion seeing the values as they are at its line. It changes the test and eval runners and scoring, so it needs a proposal.
- [x] **21. `corvid replay` needs `--source`** Fixed 2026-12-09: a trace made by `corvid run`, on either tier, names its program by the way from the trace to the source, every replay mode reads it, and a divergence says the step, the trace line, what was recorded and what the run did. because interpreter traces do not record the source path, and a divergence prints a raw Rust debug struct.
- [x] **22. `corvid contract ts-client --out client.ts` creates a directory named `client.ts`.** Fixed 2026-12-09: a value that reads as a file is refused with what to pass (`--out client`); nothing is written.
- [x] **23. `corvid fmt` writes `Incident {a: 1, ..row}`, and the docs write `Incident { a: 1, ..row }` everywhere.** Fixed 2026-12-09: the formatter spaces the inside of a record's braces, as the docs do; a map's braces and empty braces stay closed. Pick one.
- [ ] **23a. Convert the Corvid programs written inside Rust test files to `calc` and the new lambdas.** Filed 2026-12-09 with the `calc` conversion: about 60 declarations and 220 lambdas in test sources still say `fn` and compile with the deprecation warning. They must be converted before the release that removes `fn`; so must the keyword in a Python import's signatures.
- [x] **24. Constant overflow (`9223372036854775807 + 1`) is caught only when run.** Fixed 2026-12-10, as the first slice of Phase 3 of the calc project: `Int` arithmetic on constants that can never succeed (overflow, division or modulo by zero) is `E0268`, evaluated by the function the interpreter runs. Evaluating a `calc` on constant arguments is the rest of Phase 3.

### Install and release

- [ ] **25. Native builds need a system C compiler** (Visual Studio Build Tools on Windows, Xcode command line tools on macOS), and the README's install section does not say so.
  - [x] Short term: document it. Done 2026-12-09: the README's install section says what runs with nothing else installed and what a native build needs on each system.
  - [ ] Long term: bundle a linker so installing Corvid is the only step. **Decided by the owner 2026-12-09: do it.** Corvid already generates the machine code; only the final link uses the system compiler (`link.rs` and the two library link steps in `cdylib.rs`), and nothing is compiled from C at build time. What has to ship with the linker is each platform's startup and system-library files, and the runtime archive must be built to match them. A proposal first, with sizes and licences, then one platform at a time starting with Linux; the system compiler stays as the fallback when one is installed.
- [ ] **26. Publish prebuilt binaries** for Windows x64 and Arm, macOS Arm and Intel, Linux x64 and Arm, so the installer never falls back to building from source.
- [ ] **27. Ship a prebuilt WebAssembly runtime** so `--target=wasm` does not need rustup.
- [x] **28. `rust-version = "1.98"` is stricter than needed** Fixed 2026-12-09: it is `1.94`, the oldest Rust the released feature set builds with (a model-engine dependency needs it); the default feature set alone checks clean on 1.89. The pull-request release archive check builds with the declared version, and refused two lower attempts. Releases keep building Linux binaries with 1.98, now named in the release workflow.: the workspace builds and passes tests on 1.97. Set the real minimum.

### Code health

- [ ] **29. CI installs rustfmt and clippy and never runs them.** 367 files are not rustfmt-formatted (11,684 diffs) and clippy warns even in the small front-end crates. One cleanup, then `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` in CI.
- [ ] **30. `corvid-runtime` has 466 `unsafe` blocks, 52 `// SAFETY:` comments and 220 exported C functions.** Add `#![deny(clippy::undocumented_unsafe_blocks)]` and document each block.
- [ ] **31. `corvid-runtime` depends on `corvid-syntax`, `corvid-resolve`, `corvid-types` and `corvid-ir`.** Move the compiler-side parts out so the runtime sits below the compiler.
- [ ] **32. Very long functions.** `eval_expr` in `crates/corvid-vm/src/interp.rs` is about 1,050 lines and `dispatch_evaluated_call` about 690. Split into handlers per expression or call kind.
- [ ] **33. Suppressed warnings**: 76 `allow(dead_code)`, 43 `allow(unused_imports)`, 38 `allow(clippy::too_many_arguments)`. Remove dead code and unused imports; replace long parameter lists with structs.
- [ ] **34. About 250 `unwrap()` calls in runtime production code**, mostly `lock().unwrap()`. A poisoned lock crashes the user's program. Return errors or recover.
- [ ] **35. Dozens of `#[path = "..."]` module attributes.** Use Rust's standard module layout.
- [ ] **36. Repository root clutter**: `ROADMAP.md` (826 KB), `dev-log.md` (1.5 MB), `learnings.md` (521 KB). Move history into folders and keep short indexes in the root. `FEATURES.md` is stale: it says v0.2 is "in progress" and shows v0.1 test counts. Also stale, found 2026-12-09: the README's package-manager section says no manifest exists yet, while Homebrew and Scoop manifests have been published since v0.2.0; rewrite it from what each manager installs today.
- [ ] **36a. Deep recursion overflows the interpreter's stack.** Found 2026-12-10 while adding a step budget: a recursion about 150 calls deep killed a test thread, and a deeper one would end `corvid run --target interp` with a crash instead of an error. Stronger: a recursion limit that fails with a typed error naming the call, on a stack sized for it, as the budgeted evaluation now has.

## Part B: market-readiness checks

Built as repeatable checks, run again before every release, each result recorded under `docs/launch/`.

- [ ] **37. Outsider test.** Protocol written 2026-12-10: [`outsider-test.md`](outsider-test.md), with the brief, what is recorded, the feedback form and how findings are filed. Open: the project's own dry run of the brief, then the first round, which needs five outside developers (the owner's to find). A short brief (a small app: tickets with AI triage, an approval step and a web page) and a feedback form. Five developers who have never seen Corvid build it from the public docs alone; their time and every place they got stuck are recorded, and each stuck point is filed as an issue. Done when the protocol is `docs/launch/outsider-test.md` and the first round's findings are filed.
- [ ] **38. Head-to-head build.** The same app in Corvid and in a typical stack (Next.js, FastAPI, LangChain): lines of code, files, languages and config files, build time, and the bugs the Corvid compiler catches that the other stack ships (missing approval, stale write, renamed field, leaked secret, unbounded cost). Both versions live in the repository and are re-run in CI. Done when `docs/launch/head-to-head.md` is published with numbers reproducible by one command.
- [ ] **39. Performance benchmarks.** Requests per second and latency for `corvid serve`, cold start, compile time for a generated project of 1,000 files, native against interpreter speed, memory use; compared with an equivalent FastAPI and Node.js service. Done when they run in CI, results are tracked over time, and a claim such as "roughly Rust speed" links to a benchmark that proves it or is removed.
- [ ] **40. External security review.** A review scope covering sign-in and sessions, CSRF, approvals, delegation grants, the MCP endpoint, secrets handling and the 220 exported C functions. Done when the scope is ready for an outside reviewer and threat-model notes exist for each area.
- [ ] **41. Stability promise.** `docs/stability.md`: what may change between 0.x releases, how long deprecated syntax keeps working, how breaking changes are announced, how `corvid fmt` migrates code. Done when it is published and the `fn` to `calc` migration follows it.
- [ ] **42. Launch gates.** A `corvid launch-check` script or CI job that fails unless every item under "Wrong results" is fixed, every README and book example runs with one command and no credentials, the tour demos pass, and the browser playground (item 48) loads the curated examples. Done when the gate runs in CI on every release branch.

## Part C: language gaps that block real apps

- [ ] **43. Modules.** Beyond the fixes under "Wrong results": a suite of programs of several modules sharing records, sum types (with and without data), aliases, effects, tools and mocks across files, run on every tier; and the planned `public import ... use ...` re-export. Done when a 10-module example app passes on the interpreter and natively.
- [ ] **44. User-defined generics.** Planned for after v1.0 today. Write the proposal now (type variables in the checker, monomorphization in every backend, interaction with effects, `Grounded<T>` and refinements), and decide whether a minimal version (generic calcs and records) ships before v1.0. Done when the proposal is decided and recorded.
- [ ] **45. Native code for real apps.** Programs that use tables run only on the interpreter, and servers often cannot build natively. Bring tables, the `Caller` parameter and the common builtins to native. Done when `examples/project_board` and the help desk app build and serve natively with results identical to the interpreter's.
- [ ] **46. Frontend components.** UI is built by concatenating HTML strings today. Design a typed component model: typed props and local state, reactive updates, events bound to declared actions, escaping by default. Done when the project board is rewritten with components and no HTML strings, and the proposal states how components compose with actions, permissions and streaming.
- [ ] **47. JavaScript and Python interop.** Typed imports of npm packages in the browser tier and smoother Python library use on the backend, with effects declared at the boundary. Done when one example uses a real npm package (for example a chart library) and one a real Python library, both type-checked.
- [ ] **48. Package registry and playground.** A hosted package registry (publish, version, install, signatures) and a browser playground that runs the curated examples with nothing installed. Done when `corvid add <package>` installs from the registry and the playground link is on the README.
- [ ] **49. Tooling.** A debugger (breakpoints and stepping in the interpreter, through the language server), doc comments shown in hover and `--help` (moved before v1.0), and the testing fixes of items 4, 7, 10, 11 and 14. Done when VS Code can set a breakpoint in a `.cor` file and inspect values.

## Part D: cross-tier features

Possible only because one compiler sees the frontend, the backend and the AI. Each needs a proposal answering the three-tier questions, a tour demo, and tests in every tier it touches.

- [ ] **50. UI that knows permissions.** A button or form for an action the current user cannot call is never rendered, and the UI, the API and the assistant's tool list always agree. Done when removing a role hides the button, refuses the API call and removes the assistant tool, from one declaration, with a test for each.
- [ ] **51. AI cost per click.** Extend the worst-case cost per agent to every route, action, button and form; show it in the dev console and the language server ("this button can cost up to $0.04"); allow `@budget` per user, per session or per screen. Done when the dev console shows cost per interaction and a per-user budget is enforced in a test.
- [ ] **52. One bug report replays the whole session.** A built-in "report a problem" component captures the trace of the user's session across UI, backend, agents and models, replayable with `corvid replay`, with secrets and personal data redacted. Done when a recorded browser session replays to the same result and redaction is tested.
- [ ] **53. Typed screen state for assistants, checked by the compiler.** A screen declares the record an assistant may read, and the compiler holds the screen and the shared state together, so a private field is never exposed by accident. Done when adding a private field to the screen's record does not reach the assistant, with a test.
- [ ] **54. Generated admin and approval screens.** From declared tables, actions, roles and `@approval` policies, working admin and approval screens with no frontend code, on the component model of item 46. Done when `corvid serve` offers an admin screen for the help desk app and an approval queue screen, both respecting permissions.
- [ ] **55. Data classification all the way to the screen.** Effect data labels such as `data: financial` or `data: personal` follow values into the UI; a labelled value cannot be rendered on a screen, written to a log or sent to a prompt unless the source allows it. Done when rendering a financial value on an unauthorized screen is a compile error, with a tour demo.
- [ ] **56. User feedback becomes tests.** `corvid eval-from-feedback` wired to a UI component: a thumbs-down on an AI answer captures the trace and creates a redacted eval fixture. Done when a thumbs-down in a demo app produces a fixture `corvid test` runs.
- [ ] **57. Rename safety across tiers, as the hero demo.** It works and nobody knows it. A tour demo and a short recorded walkthrough: rename one field and watch the compiler flag or fix the form, the API, the TypeScript client, the SDKs and the agent's tool schema. Done when the demo is on the README and runs with one command.

## Positioning

Lead with: "The language for building AI apps you can trust: one program, one compiler, from the button to the model." Demo items 57, 51 and 52 and the cross-tier calc validation first. Do not claim "general-purpose language" or "single native binary" until items 44, 45 and 46 land; `corvid claim audit` must enforce this.

- [x] The README leads with building the whole application (2026-12-09, the owner's text): one program for the interface, the backend, the database and the AI, with safety as one of eight reasons and not the frame.
- [ ] **The claim inventory does not carry the README's claims.** `corvid claim audit` reads `docs/meta/launch-claim-audit.md`, which was written for the old front page. Each sentence under "Why developers choose Corvid" and each row of the comparison table needs a row there with its evidence, and the two phrases above ("general-purpose language", "single native binary") need a check that fails if the README uses them before items 44, 45 and 46 land.

## What already works, and must not break

All tour demos type-check. 12 of 14 deliberately unsafe programs are rejected (approval, budgets including loops and fan-out, confidence, taint, secrets in prompts and returns, exhaustiveness, refinements, Postgres passwords in source). Replay is exact and detects divergence. Native and interpreter results match on shared programs. Serve, actions, revision conflicts, validation, streaming, OpenAPI, the app contract, the TypeScript client and the SDKs all work. Each is added as a regression test where it is not already covered.

## Needs the owner

- **37:** five outside developers have to be found and asked; the protocol and the form can be written without them.
- **40:** the outside reviewer is the owner's to choose and pay; the scope and threat-model notes can be written without one.
- **48:** a hosted registry and a hosted playground are hosting decisions.
- **25, long term:** bundling zig or LLD ships a third-party binary. The [proposal](../proposals/bundled-linker.md) is written (2026-12-09) and waits on five decisions: the order of platforms, macOS library stubs, where LLD comes from, the Windows toolchain, and download size.
- **26:** a release is the owner's go-ahead each time.
