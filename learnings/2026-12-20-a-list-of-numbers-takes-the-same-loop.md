# A list of numbers takes the same loop as any other list

In a built program, `map`, `filter`, `any`, `all` and `fold` run as one loop the compiler writes, whatever the list holds. A list of numbers no longer takes a separate path through the runtime. Measured on an Apple M3, the loop is as fast as that path was for `map`, `filter` and `fold`, and about a third faster for `any` and `all`.

A function passed to one of them that can fail is now caught by a `try` around the call in a built program too, for a list of text or records as for numbers. The loop stops at the first item whose function failed, as `corvid run` does, and releases what it had made.
