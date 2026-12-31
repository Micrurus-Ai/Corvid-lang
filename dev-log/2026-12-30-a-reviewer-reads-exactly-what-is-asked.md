# A reviewer reads exactly what is asked

An automated review of #1104 found that two different requests could be shown alike. It was merged without an answer.

An approval is shown as a call, `Pay("Ana", "rent")`. A text was put between quotes as it was, so a quote inside it looked like its end. `Pay("a\", \"b", "c")` and `Pay("a", "b\", \"c")` were both written `Pay("a", "b", "c")`. The person who asks writes some of those texts, so they could make a request read as another.

## What changed

- A text is written as source writes it, by the function the language already has for that. Two calls that differ are never written alike.
- A character that draws nothing, or that turns the direction the line is read in, is written as its number: `photo_\u{202e}gpj.exe`, which otherwise looks like `photo_exe.jpg`. The two joiners are left alone, since Persian and Hindi words and many emoji are written with them.
- The key of a map is the sender's text as well. One that is not a plain name is written in quotes.

The approvals page, the page after a decision and every sentence that names a call use this one function, on both servers.

## What is left

A requester who types `<redacted>` is shown as `hidden`, as a secret is, because a secret's place is kept as that same text.

## Tested

What ran and its results are in the pull request.
