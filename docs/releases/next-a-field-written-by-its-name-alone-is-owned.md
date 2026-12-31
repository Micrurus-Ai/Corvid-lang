# A field written by its name alone is owned

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built program keeps the text in a field written by its name alone.** `Card { title }` with text made at run time could stop a built program with "the cycle collector found a reference ... which is not a live value". It now gives what `corvid run` gives.
