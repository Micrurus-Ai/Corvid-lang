# A corrected form keeps its place

This page is the record the next release's notes copy under "What was fixed". It is not a release's notes by itself.

## What was fixed

- **The last form on a page says it was done.** When a sent form was the only one, and the page it came back to had none left, nothing was said, focus went to the top and the address kept `#corvid-done`. The page now says "Approve: done." and focus goes to those words. For this, every page a person opens loads the page script in a program that has an action, where only a page with a form did.
- **Focus goes back to the form that was corrected.** On a page with two forms for one action, sending the second, having it refused, and correcting it put focus in the first.
- **An unfinished number does not empty its field.** On a live page, typing `40e` or `-` in an optional number removed the number that was there. It is refused in the rule's words now, and the last number is kept.
