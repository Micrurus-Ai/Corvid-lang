# An endless recursion stops alike on both engines

A program's agent calls nest at most 10,000 deep, on the interpreter and in a program built with `corvid build`. A recursion that never reaches its base case stops with:

```
corvid: runtime error: calls nested more than 10000 deep, so the run stopped; a recursion that never reaches its base case does this
```

The program exits with status 1.

In a library, the host's call returns a runtime error with that sentence, and the host keeps running.

Before, a built program had no limit and crashed when its stack ran out.
