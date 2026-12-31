# The starter's form holds a field's rule

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**The React starter's form holds the rules your program declares.** A box for `seats: Int where between(1, 9)` sent 10 and showed the server's refusal. Now the page says "Write a number between 1 and 9." and sends nothing. A length, `not_blank` and `at_most_places` are held too, and your own words from `else "..."` are said.

**An empty amount, date or currency is held in the page.** It was sent as `""`, and the server refused it.

**A whole number is never changed as it is sent.** A page holds whole numbers exactly up to 9007199254740991. The box now refuses one past it, where it sent another number.

**The development server leaves your own pages alone.** It passed `/stockroom` on to the app because a route answers `/stock`. In a starter you already have, copy `vite.config.ts` from a new one.

## Added

**A field of `CorvidAgentForm`** can have `min`, `max`, `pattern` and `inputMode`, and the sentences `refused` and `unreadable`, which the form says in place of the browser's own words. A starter written by this release needs the `@corvid-lang/react` of this release.
