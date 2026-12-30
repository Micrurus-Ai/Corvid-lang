# A starter form sends each input as its type

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**The React starter compiles whatever your actions take.** `corvid generate frontend` made a text box for every input and passed its text on, so an action that takes a `Bool`, a choice, a list, a map or a record gave a project that did not build. Now a `Bool` is a checkbox, a choice is a list to choose from, a number must be filled in, and an `Option` left empty is `None`. A list, a map or a record inside the input is written as JSON, and the form says so when the text is not JSON.

An action that takes a file has a sentence in place of a form: the generated client cannot send a file to an action yet.

## Changed

**`CorvidAgentForm`** gives `""` for a box nobody touched, where it gave nothing. Its fields can also be `checkbox` or `json`, have `options`, and be `required`.
