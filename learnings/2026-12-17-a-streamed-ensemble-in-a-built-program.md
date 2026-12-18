# A streamed prompt with an ensemble runs in a built program

2026-12-17

A prompt that streams text and declares an `ensemble` now builds with `corvid build`, and the built program runs it as `corvid run` does: the members are asked, they vote, and the loop reads the winning answer as one piece.

```corvid
model a:
    temperature: 0.1

model b:
    temperature: 0.5

model c:
    temperature: 0.9

prompt explain(topic: String) -> Stream<String>:
    ensemble [a, b, c] vote majority
    """Explain {topic}"""

agent main() -> String:
    out = ""
    for piece in explain("tides"):
        out = out + piece
    return out
```

- Before, the build was refused with "a streamed answer with an `ensemble`".
- A stream of typed items with an ensemble (`-> Stream<Step>`) is still refused by name in a built program, because `corvid run` fails it today ([#856](https://github.com/Micrurus-Ai/Corvid-lang/issues/856)).
