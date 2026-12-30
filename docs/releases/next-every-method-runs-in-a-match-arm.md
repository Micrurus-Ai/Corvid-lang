# Every method runs in a match arm

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built program runs any method in a `match` arm and in either branch of `a if condition else b`.** Native code accepted only some methods there, so a line such as `names.join(", ") if wide else names.slice(0, 2).join(", ")` made `corvid build` refuse a program that `corvid run` ran.
