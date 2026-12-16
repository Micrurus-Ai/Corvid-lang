### A text box of several lines carries no `pattern`

**Why.** The AI tester on 0.2.4 saw `pattern="..."` on a generated `<textarea>`. HTML defines `pattern` on a one-line field only, so the page was not valid and the attribute did nothing. The code's own comment already said a box of several lines has none (issue #687, part of readiness item 156).

**What this change does.**
- A field that must not be blank keeps `required` and its least length on both controls, and the `pattern` only on a one-line field. The server's check decides either way, as before.
- The testing chapter no longer says "slice 46h" or "see the known defect below", which pointed at nothing.

**Tested.** A new test draws a form with a short and a long text that must not be blank and holds both controls; the file's other five tests pass. Before the fix the tester saw the attribute on the published 0.2.4; I did not run the new test against the old code.

**Not tested.** In a browser. A browser's `required` accepts a box holding only spaces, so for a long text the blank check is the server's alone; that was already so in effect, since the attribute did nothing.
