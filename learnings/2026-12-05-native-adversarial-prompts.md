# 2026-12-05: `adversarial:` with `corvid build`

A prompt that checks an answer by having a second prompt challenge it now builds with `corvid build`:

```corvid
prompt verify(question: String) -> Verdict:
    adversarial:
        propose: propose_answer
        challenge: critique
        adjudicate: weigh
    """Verify"""
```

The three prompts are asked in turn, each shown the earlier answers, and the trace records whether the adjudicator found a contradiction, the same as with `corvid run`.

- Each of the three prompts must itself build with `corvid build`; if one uses a clause that does not yet, the build says which.
- `adjudicate` is a keyword, so the adjudicating prompt needs another name.
