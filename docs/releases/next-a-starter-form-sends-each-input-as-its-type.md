# A starter form sends each input as its type

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**The React starter compiles whatever your actions take.** `corvid generate frontend` made a text box for every input and passed its text on, so an action that takes a `Bool`, a choice, a list, a map or a record gave a project that did not build. Now a `Bool` is a checkbox, a choice is a list to choose from, a number must be filled in, and an `Option` left empty is `None`. A list, a map or a record inside the input is written as JSON, and the form says so when the text is not JSON.

An action that takes a file has a sentence in place of a form: the generated client cannot send a file to an action yet.

**The React starter reaches your app.** A browser blocked every call it made, because the page and `corvid serve` were at two addresses. `npm run dev` now passes the calls on to `corvid serve`, at `http://localhost:8080` unless `VITE_CORVID_BACKEND` names another address. In a starter you already have, copy `vite.config.ts` and `src/client.ts` from a new one.

**The starter can be used with a keyboard and a screen reader.** Each button is named for its action, a result is announced, and focus is drawn.

## Changed

**`CorvidAgentForm`** gives `""` for a box nobody touched, where it gave nothing. Its fields can also be `checkbox` or `json`, have `options`, and be `required`.
