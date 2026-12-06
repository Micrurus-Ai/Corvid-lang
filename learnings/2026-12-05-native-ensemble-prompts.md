# 2026-12-05: `ensemble` and `calibrated` with `corvid build`

A prompt answered by several models at once now builds with `corvid build`:

```corvid
prompt answer(question: String) -> String:
    ensemble [a, b, c] vote majority weighted_by accuracy_history
    calibrated
    """Answer {question}"""
```

The members are asked together, the answer most of them give wins, and the trace records the vote (`ensemble_vote`), the same as with `corvid run`. `calibrated` records how often each model is right, and `weighted_by accuracy_history` weights the vote by it. `on disagreement escalate_to judge` sends a split vote to another model.

- `ensemble` goes before `calibrated`.
- Not yet with `corvid build`: an ensemble whose answer is a record, a list or another type. Text, whole-number and boolean answers build; the rest run with `corvid run`.

For tests: with `CORVID_TEST_MOCK_LLM=1`, name a reply `answer@a` to give model `a` its own answer, and set `CORVID_TEST_MOCK_LLM_CALIBRATION='{"answer@a": true}'` to report its answers correct.
