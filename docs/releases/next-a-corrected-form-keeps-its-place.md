# A corrected form keeps its place

This page is the record the next release's notes copy under "What was fixed". It is not a release's notes by itself.

## What was fixed

- **Focus goes back to the form that was corrected.** On a page with two forms for one action, sending the second, having it refused, and correcting it put focus in the first.
- **An unfinished number does not empty its field.** On a live page, typing `40e` or `-` in an optional number removed the number that was there. It is refused in the rule's words now, and the last number is kept.
