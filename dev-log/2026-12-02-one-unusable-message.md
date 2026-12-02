# 2026-12-02: An unusable answer reads the same on both tiers

**What changed.** Both tiers decode a tool's or connector's answer with the same public JSON decoder. They wrapped its message differently, though, so `failure.message`, and the line an uncaught failure prints, depended on which tier ran:
- **Interpreter:** ``unusable reply: tool `x`: <decoder message>``.
- **Native code:** ``unusable reply: tool `x`: the answer does not match the declared type <decoder message>``. It also called a connector a tool.
- **`on failure` reasons:** a connector's reason differed between tiers in the same way.

Now one place words each of them, in `corvid-public-json`:
- `unusable_answer(kind, call, problem)` for the failure.
- `response_mismatch(ty, types, error)` for a connector's problem and its `on failure` reason, with `declared_name` moved beside it.

Native code asks the runtime whether a call is a connector (`is_connector_call`) and words it as one. Its stop line is now `corvid: unusable reply: …`, as the interpreter's error reads.

**Tests:**
- A parity test runs a tool declared `Int` that answers with text on both tiers, and requires the same `failure.message`, leak-checked.
- The connector body tests, the failure-value contract tests, and the vm, runtime and public-json lib tests pass unchanged.

Closes the roadmap item filed by FV-2.
