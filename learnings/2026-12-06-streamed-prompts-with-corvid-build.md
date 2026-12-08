# 2026-12-06: reading a streamed answer with `corvid build`

A prompt that returns `Stream<String>` now builds with `corvid build` when a `for` loop reads it:

```corvid
prompt explain(topic: String) -> Stream<String>:
    with max_tokens 200
    """Explain {topic}"""

agent main() -> String:
    answer = ""
    for piece in explain("tides"):
        answer = answer + piece
    return answer
```

Each piece arrives as the model sends it. `with max_tokens` stops the stream at the same piece as with `corvid run`, a `try` around an agent that reads a stream catches a stream that fails midway, and a recorded run replays in the built binary.

A loop that leaves early (`break`, `return`) cancels the request.

Not yet with `corvid build`, each refused by name: `min_confidence` and `escalate_to`; a streamed prompt with a `route`, `progressive`, `rollout`, `ensemble`, `adversarial`, `cacheable`, a `judged` guard, `cites strictly`, `calibrated` or `with batch`; a stream of typed items (`Stream<Review>`); a stream an agent returns or yields. These run with `corvid run`.

Fixed for `corvid run`: a streamed prompt with a history parameter now drops the oldest history to fit its model's context window, as a prompt that answers whole always did.

For tests: the stand-in model streams an answer in pieces of `CORVID_TEST_MOCK_LLM_STREAM_CHARS` characters, and cuts a prompt's stream after the number of pieces `CORVID_TEST_MOCK_LLM_STREAM_FAILS_AFTER` gives it (`{"explain": 2}`).
