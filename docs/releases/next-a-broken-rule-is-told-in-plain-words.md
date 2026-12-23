# A broken rule is told in plain words

This page is the record the next release's notes copy under its own heading, because the words a run, a built program and three compile errors say changed for a program that worked on 0.2.7-beta.2. It is not a release's notes by itself.

## What changed

A value that breaks a built-in rule without `else` words (`between`, `len_between`, `not_blank`, `at_most_places`) is told the plain sentence a server already said for it, then the value, then the rule as the source spells it. This holds where a run stops (`corvid run`, `corvid test`, `corvid serve`), where a built program stops, and in the compile errors E0402 (a constant given to a field), E0406 (a constant argument) and E0269 (a constant call that can never succeed).

- A field. For `name: String where len_between(1, 10) and not_blank` and the value `"   "`:
  - before: "`Order.name` must be len_between(1, 10) and not_blank, but this value is \"   \""
  - now: "`Order.name`: Write text of 1 to 10 characters that is not blank (this value is \"   \", which `len_between(1, 10) and not_blank` refuses)"
- A parameter. For `limit: Int where between(1, 50)` in a call to `page` with `500`:
  - before: "`limit` is 500, outside `between(1, 50)`, in this call to `page`"
  - now: "`limit`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses, in this call to `page`)"
- A list is asked to be sent: "`names`: Send a list of 1 to 3 items (this value is a list of 4 items, which `len_between(1, 3)` refuses, in this call to `count`)".

A rule with `else` words is told in those words, as before.

## Who is affected

A tool, test or log reader that matches the text of a stopped run, a built program's stop, a compiled library's `CORVID_CALL_RUNTIME_ERROR` message, or the message of E0402, E0406 or E0269, for a rule without `else` words.

## What to do

Read the new words. The error codes, where each error points, the exit status of a stopped run, and what is accepted or refused are unchanged.
