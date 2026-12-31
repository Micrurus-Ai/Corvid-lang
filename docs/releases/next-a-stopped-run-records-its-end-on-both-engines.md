# A stopped run records its end on both engines

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Changed: the words a stopped run is recorded with

**A run that stops is recorded with the words it stopped with, without where in the source it stopped.** Before, the interpreter recorded `"error": "[141..149] unusable reply: ..."`; now it records `"error": "unusable reply: ..."`. The place is still printed, as a file, line and column, when the run stops. A trace recorded by an earlier release, with the offsets, still replays: replay leaves them out when it compares the recorded error with the live one.

## Fixed

**A built program that stops now records that it stopped.** Its trace used to end at the last event before the stop. Now it ends as the interpreter's does: each agent still running is recorded as finished and not `ok`, then the run as failed, with the same words.
