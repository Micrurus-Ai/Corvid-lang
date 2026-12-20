# Mocking a tool or prompt through a module imported whole

Status: proposed 2026-12-17. Grammar shared with the interface side, so it waited one working day for an objection before it was built (AGENTS.md, "Decide by these rules, then build"). No objection came. All three slices built 2026-12-21; `E0062` is retired.

## The gap

A test file mocks a tool or prompt it imported by name:

```corvid
import "./ai" use lookup

mock lookup(id: String) -> String:
    return "doc " + id
```

A program that imports the module whole, the way a larger program usually does, has no way to write the same mock:

```corvid
import "./ai" as ai

mock ai.lookup(id: String) -> String:   # refused today, E0062
    return "doc " + id
```

Since 2026-12-17 the compiler refuses this with a message that says it is not built and what works today: add `use lookup` to the import line and write `mock lookup(...)`. That works, but it makes a test change its import to reach a name the program already reaches as `ai.lookup`, and it brings a bare `lookup` into scope where the file may already have one.

## The design

A mock names its target the way a call names it. If the program calls `ai.lookup(id)`, the test writes `mock ai.lookup(...)`:

```corvid
# main.cor
import "./ai" as ai
import "./search" as search

agent answer(id: String) -> String:
    return ai.summarize(search.lookup(id) + ai.lookup(id))

mock ai.lookup(id: String) -> String:
    return "doc " + id

mock search.lookup(id: String) -> String:
    return "hit " + id

mock ai.summarize(text: String) -> String:
    return "short: " + text

test an_answer_reads_both_sources:
    assert answer("7") == "short: hit 7doc 7"
```

The rules are the ones a mock already has, unchanged:

- The target is a `public` tool or prompt of the module. Anything else is refused with `E0916`, which says what the name is and what a mock can replace. A name the module does not make `public` is refused as a call to it is.
- The mock must have the target's parameters and return type, read in the module that declares it.
- The mock replaces the declaration, not the name, so it answers every call to it: `ai.lookup(...)` in the test, and `lookup(...)` made inside `ai.cor`.
- A mock applies to the tests of the file it is written in (decided 2026-12-09).

Grammar, one change to one production in [`grammar.md`](../reference/grammar.md):

```
mock_decl ::= 'mock' (IDENT '.')? IDENT params '->' type_ref uses_clause? ':' INDENT block DEDENT
```

## Alternatives considered

Judged by the syntax rule: a first-time reader understands it, nothing that does not earn its place, one obvious way, the common case shortest.

1. **`mock ai.lookup(...)`, chosen.** It is written exactly as the call it replaces is written, so a reader who knows the program already knows the form. No new word and no new punctuation: the dot already means "the `lookup` inside `ai`" everywhere else in Corvid.
2. **Keep `use` as the only way (today's state).** One spelling, but the test must change the program's import style to reach a name, and two modules that both export `lookup` need `use lookup as search_lookup` renames to be mocked side by side. The mock would then read differently from every call it replaces. That is a papercut kept for no gain.
3. **`mock lookup from ai(...)` or `mock lookup in "./ai"(...)`.** A new word in a position no other declaration uses it, and a second way to say "the `lookup` of `ai`" that the language already says with a dot. It fails "one obvious way".
4. **A block, `mock ai:` with the mocks indented under it.** Groups the mocks of one module, but adds a nesting level and a form found nowhere else, for a saving of three characters per mock. A file with one mock pays the most.
5. **The module's path, `mock "./ai".lookup(...)`.** Repeats what the import line already says, and breaks when the import moves. Noise.

Is there now a second way to name the same target? Yes, exactly as there is for a call: `lookup(...)` after `use lookup`, or `ai.lookup(...)` after `as ai`. The mock follows whichever way the file imports, so in a given file there is still one obvious way: write the mock the way you write the call.

## The three tiers

- **Backend.** A tool in a module imported whole is usually the edge of the system (a database lookup, a connector call). A test can now replace it without changing how the program imports it.
- **AI.** A prompt in a module imported whole is mocked the same way, so a test of an agent that calls `ai.summarize` runs with no model and no key.
- **Interface.** A page or action test that reaches a tool through a module gets the same replacement. Nothing about mocks is visible to a page.
- **An assistant.** A mock is test source. It is never exposed to an assistant and never reaches a built program. A coding AI that asks the compiler what a test replaces gets the resolved declaration, the same answer for both spellings.

## Interpreter and native code

The mock is resolved at compile time. The checker already records, for a mock of a name imported with `use`, which declaration it stands in for (`imported_calls` at the target's span), and lowering gives the `IrMock` that declaration's id in the merged program. `mock ai.lookup` records the same thing through the same path a call `ai.lookup(...)` uses (`ModuleResolution::lookup_member`), so the IR is identical whichever way the target is written. Nothing in the interpreter changes: `with_mocks` in `corvid-vm` already dispatches by id.

`corvid test` runs a file's tests on the interpreter. A built program carries no tests and calls no mock; the ownership pass passes `ir.mocks` through and code generation does not read them. So the native half of this feature is the native half of running tests at all, which is not built for any test feature, and this design adds nothing that would make it harder: a native test runner reads the same `IrMock` with the same target id. The proof test for this slice runs the test file through `corvid test` and asserts the same result for the two spellings.

## What it lets a test do that it cannot today

- Mock a tool or prompt of a module imported whole, without changing the program's import line.
- Mock two tools of the same name from two modules side by side (`ai.lookup` and `search.lookup`) with no renaming.
- Read the same as the program: the test's `mock ai.lookup` and the program's `ai.lookup(...)` are visibly the same thing, so a search for `ai.lookup` finds both.

## Stability

Only adds a form that was refused. No program that compiles today changes meaning. `E0062`, the refusal of the form, stops being produced; under [the stability promise](../stability.md) its number is not reused for another error.

## Slices

1. **Grammar and parsing.** Built 2026-12-21. `MockDecl` gains an optional module part; the parser accepts `mock ai.lookup(`; `grammar.md` and its drift test change together; the formatter, the language server's go-to-definition and the differential verifier's renderer print the qualified form. `E0062` is retired.
2. **Checking.** Built 2026-12-21. The resolver resolves the module part as an import alias. `check_mock` finds the member with `lookup_member`, refuses a member that is not `public` as a call does, refuses a declaration that is not a tool or prompt with `E0916`, and records the imported target. Tests: one per refusal, and the mock held to the member's signature.
3. **Running and proof.** Built 2026-12-21. A `corvid test` test with two modules: mocks of `ai.lookup` and `search.lookup` answer calls from the test and from inside each module; the result is the same as with `use`. The testing chapter of the book, a learnings entry and the market-readiness item are updated.

## Out of scope

- A mock that reaches across files (a `mock` in `ai.cor` applying to tests in `main.cor`): decided against on 2026-12-09.
- Mocking an agent or a calc: a test runs them as written and mocks what they call.
- Running tests in a built program.
