# A recorded answer the type does not accept names its line

An answer in `answers/<prompt>.jsonl` can be wrong for its prompt: a misspelled option, a field left out. Corvid now says which line.

```corvid
choice Priority:
    Low
    Normal
    Urgent

prompt triage(message: String) -> Priority:
    "Label this ticket Low, Normal or Urgent: {message}"

agent label(message: String) -> Option<Priority>:
    return try Some(triage(message)) else None
```

If line 4 of `answers/triage.jsonl` holds `"answer": "Vehicle"`, `label` still gives `None`, and standard error says why:

```text
corvid: answered by a `try ... else` fallback: prompt `triage` has a recorded answer its type does not accept (expected one of Low, Normal, Urgent, found "Vehicle"); correct line 4 of `answers/triage.jsonl`
```

Without the `try`, the run stops with the same sentence after `unusable reply:`.

What to know:

- Only a recorded answer is reported this way. A live model's reply that the type refuses prints nothing inside `try ... else`; the fallback is your answer to it.
- `corvid test` prints the notice by the rule it uses for a missing recording: not when a passing `==` assertion holds the fallback's answer.
- A very long reason is cut at 200 characters and followed by its length.
- The missing-answer message now names the options of an optional choice (`Option<Priority>`) too, and says to write `null` for none.

A program or server built with `corvid build` prints the same notice and names the same line. Not built yet: a recorded answer refused by a `with judged` guard, and one for a prompt that returns a `Stream`, are not named by line either.

Reference: [recorded answers](../docs/reference/recorded-answers.md).
