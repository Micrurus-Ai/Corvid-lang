# A name retyped in a branch is read after it, in a built program

A name can be bound in each arm of an `if`, given a value of another type within an arm, and read after the `if`:

```corvid
agent main(flag: Bool) -> Int:
    if flag:
        word = 1
        word = "ab"
    else:
        word = "c"
    return word.length()
```

This now runs the same on the interpreter and in a program built with `corvid build`. Before, `corvid build` refused it.

A name bound *before* the `if` and given another type inside it is still refused (`E0271`), because which value a read after the `if` sees would depend on whether the branch ran. Give the new value its own name.
