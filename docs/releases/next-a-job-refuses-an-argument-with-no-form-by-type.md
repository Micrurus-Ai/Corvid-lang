# A job refuses an argument with no JSON form by its type

This page is the record the next release's notes copy under "what was fixed". It is not a release's notes by itself.

## What changed

- A job runner built with `corvid build` now builds for a program with an agent that takes a search result (`Ranked<Note>`) before its `Caller`. Before, the whole runner failed to build.
- A job naming an agent that takes a value no JSON can carry, such as a search result, is refused at that argument by a built runner. The words are the same as `corvid jobs run` gives. Before, the built runner read a search result as a record and ran the job.
- A job naming an agent whose argument holds such a value, such as `List<Ranked<Note>>`, is refused by name by a built runner (`NativeUnsupported`), which says to run it on the interpreter. A later change reads such an argument as the interpreter does (see "A job argument holding a search result runs natively").

## What did not change

`corvid jobs run`.
