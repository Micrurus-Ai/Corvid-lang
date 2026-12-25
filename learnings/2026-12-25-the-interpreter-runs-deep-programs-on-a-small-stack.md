# A deep program runs, and an endless recursion stops with a sentence

A program that nests calls deeply now runs under `corvid run`, `corvid serve` and `corvid test` whatever thread runs it. Before, a recursive agent a few calls deep could crash a debug build's server worker or test thread with a stack overflow.

A recursion that never reaches its base case stops at 10,000 nested calls:

```
calls nested more than 10000 deep, so the run stopped; a recursion that never reaches its base case does this
```

`try` does not catch it.

This holds on the interpreter. A built program (`corvid build`) has no such limit yet: one that recurses without end still overflows its stack.
