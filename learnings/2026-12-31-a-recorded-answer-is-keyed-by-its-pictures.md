# A recorded answer is keyed by its pictures

A prompt that sends pictures is answered offline as any other. Its line in `answers/<prompt>.jsonl` has `images`, each picture's SHA-256 in order. The message for a missing answer gives that line, and `corvid run --live --record` writes it. A picture that changes by one byte is another question.
