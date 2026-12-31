# A recorded answer is keyed by its pictures

## New

- **A prompt that sends pictures can be answered from recorded answers,** so `corvid test` and a run with no key work for it. A line names each picture by its file's SHA-256, in `images`, and another picture is another question. Record one with `corvid run --live --record`, or paste the line the message gives.

## Fixed

- **An answer recorded for a prompt of several messages is found.** `corvid run --live --record` wrote it under one form of the question and every run looked for another, so it was paid for and never used. Answers already recorded this way are found now. Lines written in the older form, a JSON list of messages, are still read.
