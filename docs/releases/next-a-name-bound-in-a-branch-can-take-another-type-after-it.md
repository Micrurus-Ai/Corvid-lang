# A name bound in a branch can take another type after it

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**`corvid build` failed on a program that binds a name as text in both arms of an `if`, then gives it a number after the `if`**, with "variable redeclared with different type". `corvid run` ran it. A built program now gives the number a place of its own and reads each value as `corvid run` does:

```corvid
if total > 1:
    word = "ab"
else:
    word = "c"
total = total + word.length()
word = 1.5
```

**What to do:** nothing.
