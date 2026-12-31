# Taking apart a record that holds a match builds

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**`corvid build` failed on a program that takes apart a record holding a `RegexMatch`**, such as `Hit { found, line } = hit`, with an internal compiler error. `corvid run` ran it, and reading `hit.found` built. A built program now takes the record apart as `corvid run` does.

**What to do:** nothing.
