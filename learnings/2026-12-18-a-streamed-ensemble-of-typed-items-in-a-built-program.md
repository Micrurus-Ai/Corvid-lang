# Several models agreeing on a list of items, in a built program

2026-12-18

A prompt that streams typed items and asks several models to vote now runs in a program built with `corvid build`, as it does under `corvid run`:

```corvid
prompt plan(goal: String) -> Stream<Step>:
    ensemble [a, b, c] vote majority
    """Plan {goal}"""
```

Each model answers the whole list. The list most of them gave wins, and your `for` loop reads it one item at a time. The vote is recorded the same way on both, so a recorded run replays.
