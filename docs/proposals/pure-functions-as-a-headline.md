# Pure functions as a headline feature

Set by the owner 2026-12-09. This page is the plan for the whole project. Each phase is its own slice, with its own proposal beside this one, its own dev-log entry, roadmap line and pull request, built in the order below. A phase's proposal is written when the phase starts and settles the design in a realistic program, the simpler alternatives, the three-tier answers and the proof.

## The idea

Corvid's pure function (`fn` today) guarantees that it computes only and never touches the world. Few mainstream languages can guarantee that, and Corvid can build on it: code that is pure can safely run in the browser, on the backend, in the database, in the compiler and in an AI agent's toolbox. Phase 1 gives the feature a clear name and lighter lambdas. Phases 2 to 7 turn the guarantee into capabilities a separate-stack application does not have.

## Where it sits

On the launch track, ahead of the announcement. The rename is cheapest before more people write `fn`: v0.2.0 and v0.2.1 are out with it, so `fn` stays accepted for one release with a warning and `corvid fmt` rewrites it.

Phase 1 is first because every later phase is written, documented and demonstrated with the new word. After it the phases are independent of each other except where noted, and are built in the listed order unless a later one unblocks launch work.

## Phase 1: `calc` in place of `fn`, and lambdas without a keyword

`fn` comes from Rust, where it means any function. In Corvid it means pure. A Rust developer expects the wrong thing, a Python developer does not know the word, and a first-time reader cannot tell it means "only computes". `calc` is plain English and pairs with `agent`:

```corvid
calc priority_name(p: Priority) -> String:   # works something out
agent triage(text: String) -> Triage:        # talks to the world
```

Considered and rejected by the owner: `pure` (jargon), `rule` (odd for arithmetic and text helpers), `compute` (longer), and no keyword at all (the guarantee stops being visible, and every helper reads as an agent).

**1a. `calc`.** Accepted wherever `fn` declares a function, including `public calc` and `public(package) calc`, with unchanged meaning. `fn` stays for one release as a deprecated alias with the warning "`fn` is now `calc`; run `corvid fmt` to update". `corvid fmt` rewrites declarations. Every message that names the keyword says `calc` (for example "`calc helper` must be effect-free, but its body calls prompt `ask`"). The language server (hover, completion, rename) and the VS Code grammar follow.

**1b. Lambdas.** `Ticket.where(fn (t) -> t.priority == "urgent")` becomes `Ticket.where(t -> t.priority == "urgent")`. Forms: `t -> expr`, `(a, b) -> expr`, `() -> expr`, `(t: Ticket) -> expr`. A lambda stays pure. `->` already appears in match arms, return types and routes, so a lambda is parsed only in expression position and never as a pattern; a lambda as a match arm's body needs parentheses (`Low -> (x -> x + 1)`), and without them the error suggests them; parser tests hold every existing use of `->`, so current programs parse the same. `fn (x) -> ...` stays for one release with a warning, and `corvid fmt` rewrites it.

**1c. Migration.** Every declaration and lambda in the book, the reference, the examples, the standard library, the tour catalog, the test corpora and the `corvid new` scaffolds, converted with `corvid fmt`, which tests the rewriter. Counted on 2026-12-09: 219 declarations and 16 lambdas in `.cor` files, and about 49 declarations and 100 lambdas in documentation code blocks.

**Done when** all tests pass; the tour demos type-check; tests cover both keywords, every lambda form, lambdas in match arms and the fmt rewrites; native output matches the interpreter; and no `fn` is left outside the deprecation tests.

**To settle in the phase's proposal:** how a function type is written once `fn` is gone from lambdas; what the grammar reference and its drift test say during the deprecation release; and the release note, since this changes what every existing program is asked to write.

## Phase 2: one calc, every tier

A calc returning `Bool` is a field refinement, with a message for people:

```corvid
calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
```

That one definition validates, with the same result and the same message: the browser form before submit (the calc compiled for the web target); the backend request body, form and action input (400 naming the field); an assistant's tool call (a tool error naming the field, and the tool's description carries the rule's message); table writes; and the generated TypeScript client and SDKs where the language can express it, the server's answer otherwise. A calc used as a refinement may call only other calcs. The compiler refuses one that cannot be compiled for a tier the program uses, naming the tier and the reason.

Proof: a tour demo where changing `valid_sku` changes behaviour in every tier at once, with a test per tier.

The design and its six slices are in [a calc as a refinement](calc-refinements.md). Built so far (2026-12-10): slice 1, the syntax, the checker's rules and the interpreter, with every tier that cannot run a rule yet refusing by name.

## Phase 3: calcs evaluated at compile time

A calc called with constant arguments is evaluated during compilation, under a step limit. Refinement checks see the result, so `Order(sku: make_sku(5))` is checked before the program runs. Arithmetic overflow on constants is a compile error (`9223372036854775807 + 1` is caught only when run today). A calc that exceeds the step limit is evaluated at run time and the compiler says so; it never hangs the compiler.

Proof: tests for overflow, refinement failures through calcs, and the step limit.

Built so far (2026-12-10): constant `Int` arithmetic. `+ - * / %` on literals is evaluated while checking, by the one function the interpreter runs (`corvid_ast::checked_int_arith`); a fault is `E0268`, and refinement checks see the value. Then (2026-12-10) calcs on constants: an expression made only of constants and calls to calcs is run on the interpreter while compiling, under counted step limits; a certain failure is `E0269` and one left for run time is noted with `W0213` ([design](calcs-at-compile-time.md)). Names bound to constants are not followed yet, and the value is not written into the program.

## Phase 4: promises the compiler checks (`ensures`)

```corvid
calc refund(amount: Int) -> Int ensures result <= amount and result >= 0:
```

The promise is proven at compile time where possible, and the compiler reports which were proven. `corvid test` runs randomized tests for every calc with `ensures`, within its parameters' refinements, and shrinks a failure to the smallest input. A promise broken at run time fails loudly with the calc, the input and the promise, in every tier; it is never skipped. `requires` on a calc's parameters follows the same rules.

Proof: a calc with a deliberate bug that the generated tests find, with the shrunk input shown.

## Phase 5: calcs inside database queries

`Ticket.where(t -> is_overdue(t, today))` compiles the calc into the SQL query for SQLite and Postgres, so the database filters. The supported part is what maps to SQL with identical results: comparisons, arithmetic, boolean logic, the text tests the query surface already has, and calls to other translatable calcs. Where part of a calc cannot be translated, the program does not compile; the error names the part and suggests a fix. It never loads every row and filters in memory. `corvid migrate plan` creates indexes for translated calcs where they help.

Proof: tests on both engines with results identical to the interpreter's, and a benchmark against filtering in memory.

## Phase 6: caching, and calcs as assistant tools

**6a.** `@cached(max_entries: N)` on a calc remembers its results: written, never automatic, always bounded. It is safe because a calc's result depends only on its inputs. A cache hit shows in the trace and does not change a replay.

**6b.** A calc may declare `assistants: allow "Description"`, as an action does. It is then a tool an authorized assistant can call with no approval step, because it cannot move money, write data or reach the network. Nothing is offered unless the source says so. A call is traced as a tool event with the assistant's identity, and the calc appears in the contract and the MCP tool list.

Proof: tests for the cache bound and for hits and misses in the trace, and an MCP test that lists and calls a calc tool.

## Phase 7, decided after Phase 1 lands: placeholder lambdas

`Ticket.where(_.priority == "urgent")` for `t -> t.priority == "urgent"`: single-parameter lambdas only, one `_` per lambda. The proposal decides whether it passes the one-obvious-way rule; if it does not, the rejection and its reason are recorded.

## Non-scope

No change to what a pure function may do. No behaviour change unrelated to the phase being built.
