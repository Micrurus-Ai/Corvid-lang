# A function a native prompt calls leaks nothing

This page is the record the next release's notes copy under "what was fixed". It is not a release's notes by itself.

## What changed

- In a program built with `corvid build`, a prompt whose model calls the functions it was given no longer leaves one string allocated for each call. A long conversation, or a server running many, no longer grows its memory with every call.

## What did not change

`corvid run`, `corvid serve`, and what the model is sent or answers.
