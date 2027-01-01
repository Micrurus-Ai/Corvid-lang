# A recorded answer is keyed by its pictures

Readiness item 1211. A prompt that sends a picture was refused by recorded answers, because the picture was not in the key and one picture's answer must never be served for another.

**Decisions.**

- **The key is the text and each picture's SHA-256,** taken from the call's arguments, which both the run and a trace hold. So what `--record` writes and what a run looks for are worked out by the same function.
- **The hash is the file's,** not the base64's, so a person can check it with `sha256sum`.
- **A line without `images` does not answer a call that sent some.** It would answer for any picture without saying so.

**Found on the way.** For a prompt of several messages `--record` wrote the text as the trace holds it (`[system] ...`), and a run looked for a JSON list of the messages. The recorded answer was never found. Both now use the trace's text, which is also easier to read and to write; the JSON list is still read, and of two lines for one question the later wins.

**From the review.** A conversation written as one text loses where its messages end: one message that holds the line `[assistant] ok` reads as two. Such a conversation, found by its arguments, is known by its messages as JSON and never by its text, and `--record` says that it cannot record it. And a retry is matched by its text and its pictures apart, so new words for a refusal do not lose an answer about a picture.

**Tested.** On Linux: one program with a picture, a list of two and a prompt of several messages is recorded from a stand-in model, then answered offline on the interpreter and in native code with no further call; a changed picture is refused with its own hash. The recorded-answer tests of the runtime and the command line. **Not tested:** a prompt with pictures in `corvid serve` or a built server on recorded answers, which use the same adapter; Windows and macOS by hand.
