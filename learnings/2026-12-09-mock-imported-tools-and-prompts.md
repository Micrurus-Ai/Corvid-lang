# 2026-12-09: mock a tool or prompt your test imported

```corvid
# main.cor
import "./ai" use lookup, summarize, describe

mock lookup(id: String) -> String:
    return "doc " + id

mock summarize(text: String) -> String:
    return "short: " + text

test a_document_is_described:
    assert describe("7") == "short: doc 7"
```

`lookup` and `summarize` are declared in `ai.cor`. Mocking them from `main.cor` used to fail ("cannot call a value of type mock target"). Now it works, and the mock answers every call to the tool or prompt, including the ones `describe` makes inside `ai.cor`.

- The mock must have the imported declaration's parameters and return type.
- A mock applies to the tests of the file that declares it. A `mock` written in `ai.cor` does not reach a test in `main.cor`.

Limit today: the target must be imported with `use`. With `import "./ai" as ai` there is no way to write the mock yet.
