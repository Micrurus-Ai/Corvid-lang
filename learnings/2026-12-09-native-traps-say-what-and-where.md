# 2026-12-09: a compiled program says what went wrong and where

A native binary used to stop with one sentence for every arithmetic failure:

```
corvid: runtime error: integer overflow, division by zero, or index out of bounds
```

It now names the cause and the line, in the words `corvid run` uses on the interpreter:

```
corvid: runtime error: division by zero, at line 7
```

The causes are "integer overflow", "division by zero", "modulo by zero" and "expected a finite Float within Int range".

Limit today: the line is given for code in the program's main file. For a failure inside an imported module the cause is printed without a line.
