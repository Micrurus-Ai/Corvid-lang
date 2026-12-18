# 2026-12-17: a mock that cannot replace its target says what can

A mock replaces a tool or a prompt, declared in the test's file or imported by name with `use`. Naming anything else used to fail with "cannot call a value of type `mock target describe`". Now the message says what the name is and what a mock can replace:

```corvid
import "./ai" use describe

mock describe(id: String) -> String:
    return "x"
```

```
[E0916] error: a mock cannot replace `describe`: it is an agent imported with `use`, not a tool or a prompt; a test runs an agent as written, so mock the tools and prompts it calls
help: a mock replaces a tool or a prompt: one declared in this file, or one imported by name with `use`, as in `import "./ai" use lookup` and then `mock lookup(...)`
```

The same holds for a calc ("it is a function"), a type, and a name built into Corvid such as `ask`. A name declared nowhere is reported once, as an unknown name.

A mock of a tool inside a module imported whole is not built yet, and says so:

```corvid
import "./ai" as ai

mock ai.lookup(id: String) -> String:
    return "doc " + id
```

```
[E0062] error: a mock cannot name `ai.lookup` yet: mocking a name inside a module imported whole is not built. Import the name with `use`, by adding `use lookup` to the line that imports `ai`, and write `mock lookup(...)`; ...
```

What works today: `import "./ai" as ai use lookup`, then `mock lookup(...)`. The program can keep calling `ai.describe(...)`, and the mock answers the call `describe` makes to `lookup` inside `ai.cor`. The proposal for `mock ai.lookup(...)` is [mocking a whole-module import](../docs/proposals/mocking-a-whole-module-import.md).
