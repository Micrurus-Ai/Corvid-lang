# A lambda bound to a name reads what a call answers

A lambda bound to a name with no types written takes its parameter types from how the same body calls it. An argument that is a call of an `agent` or a `calc` now counts too, with the type that call answers:

```corvid
calc greeting() -> String:
    return "a" + "b"

agent main() -> String:
    loud = text -> text + "!"
    return loud(greeting())
```

`text` is a `String`, because `greeting()` answers a `String`. The lambda is checked with that type, so a mistake in its body is a compile error, and `corvid build` compiles it to native code. Before, `text` stayed unknown here and native code refused the program, saying to write the type.

The type is the one the call is checked to have, so an agent whose effects ground or taint its answer gives `Grounded<...>` or `Tainted<...>`, as anywhere else. The rules are the same as for any other argument: every call must give the same type, or the parameter stays unknown.

Not covered yet, and still unknown (write the type, `loud: (String) -> String = text -> text + "!"`, to fix it):

- A call of a prompt, a tool or a connector operation, a method call, an imported function or a constructor. A prompt's answer depends on its arguments (a tainted argument taints it), so it is not read before the call is checked.
- Any other expression as the argument, such as a sum: `loud(mark + "a")`.
- A name bound in the same nested block as the call, `if flag:` then `word = "b"` then `loud(word)`.
- A lambda with something other than plain bindings between it and its first use, or a lambda whose body reads a name bound again before its first use.
