# 2026-12-11: a prompt that reads grounded rows can be answered offline

```corvid-fragment
table Note grounded in notebook:
    key id: Int numbered
    text: String

prompt answer(question: String, found: List<Grounded<Note>>) -> Grounded<String>:
    cites found strictly
    "Answer {question} using only these notes: {found}"
```

The model is now asked:

```text
Answer "When is my appointment?" using only these notes: [{"id":1,"revision":1,"text":"The dentist appointment is on Tuesday at 3pm."}]
```

Before, each note was written with where it came from and the millisecond it was read:

```text
... [{"sources":[{"kind":"retrieval","name":"Note[1]","timestamp_ms":1797014495197}],"value":{"id":1,...}}]
```

Two things follow.

- **A recorded answer works.** The question no longer changes with the time the rows were read, so the line the missing-answer message tells you to paste answers the next run and every one after. An answer recorded for such a prompt before this change no longer matches; record it again.
- **The model reads less.** It is not sent, or billed for, the source list.

Nothing changes in what you get back: the answer still carries its sources, and `cites ... strictly` still refuses an answer that quotes none of the rows. A compiled program shows the model the same thing.
