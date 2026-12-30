# The formatter adds no policy that decides nothing

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**`corvid fmt` and `corvid upgrade apply` write `reviewers: may_repeat` only where a request can ask for more than one approval.** They also wrote it into an `@approval` of a single step when the file had a loop anywhere, or an `approve` that belonged to another action. The program did the same with it as without it. But if you later added a second `approve`, the compiler no longer asked you who may give it, and one person could give both.

When the rule is written in, both commands now follow the compiler's own check, and `corvid fmt` says that it did.

**What to do:** look for `reviewers: may_repeat` in your files, and remove it from an `@approval` whose request has one `approve`. `corvid check` tells you if it was needed.
