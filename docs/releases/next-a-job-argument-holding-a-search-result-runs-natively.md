# A job argument holding a search result runs natively

This page is the record the next release's notes copy under "what was fixed". It is not a release's notes by itself.

## What changed

- A job runner built with `corvid build` runs a job whose agent's argument holds a search result, such as `List<Ranked<Note>>`. An empty list is read, and an item is refused at its place with the words `corvid jobs run` gives. Before, the built runner refused the job by name (`NativeUnsupported`).

## What did not change

`corvid jobs run`.
