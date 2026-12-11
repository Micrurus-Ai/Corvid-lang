# 2026-12-10: a failing test says what went wrong, without byte positions

A test that stops with an error used to print two byte offsets before the message:

```text
Error: assert triage("...") == "Urgent" - [2321..2366] prompt `triage` has no recorded answer ...
```

The offsets are gone. The report quotes the assertion and says what went wrong.
