# A returned error is shown in words

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A person at a browser is told an action's error in words.** When an action or a route returned a case of an error type, the page showed the JSON a program reads: `{"fields":[2],"tag":"variant","type":"SignupError","variant":"ShiftFull"}`. It now says "Shift full.", or "Bad phone: too short" for a case that holds text. A conflict says what happened to the row, and a record says each field by its label.

A number a case holds is not shown, because the answer has no name for it. Return a `String` to say more.

Nothing changes for a program: the JSON answer and its status are as they were. Both `corvid serve` and built servers do this, and so do live pages.
