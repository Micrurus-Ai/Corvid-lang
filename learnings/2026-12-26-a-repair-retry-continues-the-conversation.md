# A repair retry continues the conversation, with its functions

A prompt that lets its model call functions can also say `with repair N`:

```corvid
prompt triage(text: String, lookup: (String) -> String) -> String:
    with repair 1
    with judged "names when the order shipped" min 0.5
    """Triage {text}"""
```

When the answer is refused, the retry is now one more turn of the same conversation. The model sees everything it was told so far, including what `lookup` returned, then its refused answer, then what refused it and why. It can still call `lookup`. Before, the retry was a new request with no functions and none of the conversation, so the model answered again without the facts it had looked up.

- Calls made during a retry count toward the same limit of eight calls per prompt call. Once the limit is spent, the retry may only answer.
- In a durable job the retry's turns are saved with the conversation, so a resumed job asks the model nothing again. A job saved by an earlier release resumes too.
- A trace of a run with such a retry replays, even on a release that words the refusal differently.

This runs on the interpreter (`corvid run`, `corvid serve`, `corvid test`). A program built with `corvid build` still sends the retry the old way; its half is open.
