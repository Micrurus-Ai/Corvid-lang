# A named function passed as a value builds

2026-12-16

A program that passes a named `calc` to another function now builds with `corvid build`, whatever the function takes and returns. Before, only a function taking integers and returning an integer or a boolean built, and anything else ran on the interpreter.

```corvid
type View:
    html: String

calc shown(reason: String) -> View:
    return View("<p>" + reason + "</p>")

calc recover(result: Result<View, String>, render_error: (String) -> View) -> View:
    recovered = match result:
        Ok(content) -> content
        Err(reason) -> render_error(reason)
    return recovered

agent main() -> String:
    return recover(Err("gone"), shown).html
```

What to know:

- **What builds.** A named `calc` passed as a value, and a call of a function-typed parameter (`render_error(reason)`), including in a `match` arm. The function may take and return text, numbers, records, lists, options and results, or return nothing.
- **What does not build yet,** and runs on the interpreter: a lambda that is not integer arithmetic (`o -> o.customer`), a call of a function read out of a list or a record (`handlers[0](x)`), and `map`, `filter` and `fold` with a function on a list of anything but integers. Each is refused by name at build time. They are the next steps in [function values in native code](../docs/proposals/function-values-in-native-code.md).
- **Only a `calc` can be named as a value.** An agent, a tool or a prompt named without a call is error `E0206`; wrap the call in a lambda. That is the language's rule on both tiers and has not changed.
- **A message that mentions a function type now writes it out:** `(String) -> View`, where it said `function`.
- **`std:ui` does not build yet.** This removes the first thing that stopped it; `.unwrap_or` is next.

Also fixed: a built binary stopped with "corvid_release on already-freed allocation" when a `parallel:` arm called an agent that never read a text argument it was passed.
