# 2026-12-09: keeping or dropping a confidence

A confidence stays with a value only where the type says `Uncertain<T>`.

```corvid
agent relay(label: Uncertain<String>) -> String:
    return page_on_call(label)          # the gate reads the answer's confidence

agent run(ticket: String) -> String:
    return relay(classify(ticket))
```

Declare the parameter `String` instead and `label` is a plain, sure value: the gate would read 1.0. So in a program that has a confidence gate (`trust: autonomous_if_confident(...)`), reading a model's answer as a plain value is a compile error, `E0264`, at the place it happens.

Two ways to fix it:

- **Keep it.** Declare the parameter, return type or local `Uncertain<T>`.
- **Drop it on purpose.** `classify(ticket).ignoring_confidence()` gives the plain value.

Not affected:

- A condition: `if label == "urgent":` needs nothing.
- An argument to a tool or a prompt: `page_on_call(label)` reads the confidence itself.
- A program with no confidence gate: a confidence is dropped silently, as before.

If you upgrade and a program stops compiling with `E0264`, it was passing a model's answer through a plain slot on the way to a gated call. On the interpreter the gate still saw the confidence; in a compiled binary it never did. Now both agree, and the source says which you meant.
