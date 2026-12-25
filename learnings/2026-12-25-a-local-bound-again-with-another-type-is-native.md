# A local bound again with another type is native

A name can be bound again with a value of another type, and a built program now gives the interpreter's answer:

```corvid
agent main() -> Bool:
    word = 1
    word = "a" + "b"
    return word == "ab"
```

Built, this program used to be killed by a signal, and `ready = 0` then `ready = ready == 0` failed to build. Both now run.

`corvid build` still refuses two cases by name, because which value a later read sees depends on the path the run took:

- a name given another type inside an `if` and read after it;
- a name bound before a loop and given another type inside the loop.

The refusal says to give the new value its own name, such as `word_text = ...`. Both run on the interpreter (`corvid run --target interp`).
