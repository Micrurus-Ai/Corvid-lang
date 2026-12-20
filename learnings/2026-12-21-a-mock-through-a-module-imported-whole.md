# 2026-12-21: a mock is written the way the call is

A test file mocks a tool or prompt of a module it imports whole by naming it the way the program calls it. If the program calls `ai.lookup(id)`, the test writes `mock ai.lookup(...)`:

```corvid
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

- The import line does not change, and two modules that both have a `lookup` are mocked side by side with no renaming.
- The mock answers every call to the tool or prompt: `ai.lookup(...)` in the test, and `lookup(...)` made inside `ai.cor`.
- The target must be a `public` tool or prompt of the module, as it must be for a call. A name the module keeps private is refused as a call to it is (`E0305`), and so is one it does not have (`E0306`).
- Anything else is refused with `E0916`, which says what the name is: `a mock cannot replace `ai.describe`: it is an agent of the module imported as `ai`, not a tool or a prompt; a test runs an agent as written, so mock the tools and prompts it calls`.
- The mock is held to the member's signature, read in the module that declares it.
- `mock lookup(...)` after `import "./ai" use lookup` still works. Write the mock the way the file writes the call.

`mock ai.lookup(...)` was refused until now with `E0062`, which said it was not built. That code is retired: no error gives it any more, and its number is not reused.

Tests and their mocks run on the interpreter, through `corvid test`. A built program carries no tests and no mocks.
