# A lambda bound to a name reads a name bound before its call

A lambda bound to a name with no types written takes its parameter types from how the same body calls it. A name bound after the lambda, before the call, now counts too:

```corvid
agent main() -> String:
    mark = "!"
    loud = text -> text + mark
    word = "b"
    return loud(word)
```

`text` is a `String`, because `word` is a `String` where `loud(word)` is. The lambda is checked with that type, so a mistake in its body is a compile error, and `corvid build` compiles it to native code. Before, `text` stayed unknown here and native code refused the program, saying to write the type.

The rules are the same as for a literal argument: every call must give the same type, or the parameter stays unknown. A name bound again between the lambda and the call gives the type it has at the call, never the one it had before:

```corvid
    word = 1
    echo = x -> x
    word = "b"
    return echo(word)    # x is a String
```

Not covered yet, and still unknown (write the type, `loud: (String) -> String = text -> text + mark`, to fix it):

- A name bound in the same nested block as the call, `if flag:` then `word = "b"` then `loud(word)`. A name bound before that block counts.
- A lambda with something other than plain bindings between it and its first use (a call on its own line, an `if`), or a lambda whose body reads a name bound again before its first use.
- An argument that is not a literal, a negated number or a name, such as a call: `loud(greeting())`.
