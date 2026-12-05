# 2026-12-05: grounded values inside a prompt's arguments, with `corvid build`

A prompt can take a list or a record that holds grounded values in a program built with `corvid build`:

```corvid
prompt answer(question: String, notes: List<Grounded<String>>) -> Grounded<String> uses llm_call:
    cites notes strictly
    "Answer {question} from these notes: {notes}"
```

Before, `corvid build` refused the `notes` parameter and the program ran with `corvid run` only.

The model is shown each note as `{"value": ..., "sources": [...]}`, the same text on both tiers. A parameter that is itself grounded (`doc: Grounded<String>`) is still shown as its plain value.
