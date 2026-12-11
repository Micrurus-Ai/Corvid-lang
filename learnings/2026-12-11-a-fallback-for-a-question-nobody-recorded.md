# 2026-12-11: a fallback for a question nobody recorded

A project that answers from recorded answers meets questions you did not record. Give the call a fallback and the application keeps going:

```corvid
type Priority:
    | Low
    | Normal
    | Urgent

prompt triage(message: String) -> Priority:
    "Label this ticket Low, Normal or Urgent: {message}"

agent label(message: String) -> Option<Priority>:
    return try Some(triage(message)) else None
```

`label` gives `None` for a ticket with no recorded answer. Before this, `try ... else` did not catch a missing recording: the run stopped, and under `corvid serve` the request failed with HTTP 500 whatever fallback you had written.

- It is the same line that handles a live model that is down. `else failure -> ...` reads `failure.kind` as `Model`.
- When a fallback answers for a missing recording, Corvid says so on standard error, with the question and the line to paste, so you still learn which answers are missing.
- Without a `try`, nothing changes: the run stops with that message.
- Corvid still never guesses an answer. The fallback is yours.

More in the [recorded answers reference](../docs/reference/recorded-answers.md#handling-a-question-nobody-recorded).
