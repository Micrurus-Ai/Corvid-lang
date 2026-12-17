# A built program's list methods and `append` are faster

In a built program (`corvid build`), `list.append(item)` stores the item directly while the list has room, and calls the runtime only to make the list bigger. `map`, `filter`, `any`, `all` and `fold` with a function also no longer copy the list twice. On one measured program (2026-12-17, Apple M3), those methods took about 1.47 times as long as the built-in helpers native code uses for numbers, down from about 2.1 times.

What a program computes does not change. A function that adds to the list it is mapping still sees the list as it was when the method began, on `corvid run` and in a built program alike.
