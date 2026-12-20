# Number methods that can stop, in a built program

`abs` and `pow` on an `Int`, and `sqrt`, run in a program built with `corvid build`. Where one cannot give an answer, the program stops with the same sentence as on the interpreter, and the line:

```text
corvid: runtime error: pow() overflows: 2^64 does not fit in Int, at line 3
```

Called through a library, the stop comes back to the host as a runtime error with that sentence, and the host keeps running.
