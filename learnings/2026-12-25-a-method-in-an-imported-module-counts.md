# A method called inside an imported module counts

A tool, prompt or agent called as a method, `account.drain()`, gives its caller what it does wherever the call is written: in the file being checked, or inside a module that file imports, however many modules away.

```corvid
# flow.cor
public type Account:
    id: Int

extend Account:
    agent drain(account: Account) -> Int:
        return wire(account.id)

public agent pay(account: Account) -> Int:
    return account.drain()
```

```corvid
# main.cor
import "./flow" use pay, Account

@budget($0.10)
@trust(autonomous)
agent bot(account: Account) -> Int:
    return pay(account)
```

If `wire` uses an effect that costs `$0.50` and needs a person, `bot` is refused for its trust and for its budget, as it would be if `pay` and `drain` were written in `main.cor`. Before this, the method inside `flow.cor` was not followed, and `bot` compiled.

The same holds for every effect constraint, for a call gated on confidence, and for an action, route or job that reaches `ask` through a method in an imported module (`E0747`). A module that imports another is held to the same rule: an `@trust(autonomous)` agent in it that reaches a method in the other is refused there.

Each module is checked once, before the files that import it, so following its methods costs nothing more.

Not covered yet: `import "./flow" requires @trust(...)` checks the module's exported agents against a summary made when the module is loaded, which follows neither a method nor a call into another module. The agent's own constraints, above, are not affected.
