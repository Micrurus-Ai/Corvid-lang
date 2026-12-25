# Every trace replaces the environment's secrets

A trace never holds the value of an environment variable whose name ends in `_KEY`, `_TOKEN`, `_SECRET` or `_PASSWORD`. Where such a value appears, the trace shows `<redacted>`.

```corvid
prompt deliver(token: String) -> String:
    """Send the request with {token}"""

agent send(token: String) -> String:
    return deliver(token)
```

Run with `EXAMPLE_API_KEY=abc123` set and `send("abc123")` called, the trace records the argument as `<redacted>` and the prompt as `Send the request with <redacted>`.

This was already true of `corvid run` and of a built program. It is now true of every trace: `corvid serve`'s traces of each run, a job's trace, `corvid test`, the trace tools' fresh runs, and the shadow daemon's replays. A rendered prompt and a run's error message have the value replaced inside their text; before, a prompt was replaced only when the whole prompt was the value, and an error message was not replaced.

The shadow daemon also replaces these values in every alert it writes to its log or sends.

Not covered yet: an argument or result that holds the value inside a longer string, such as `"Bearer abc123"`, is still written as it is. Only a string that is the whole value is replaced.
