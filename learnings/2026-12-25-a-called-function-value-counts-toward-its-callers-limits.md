# A function type takes only a function that computes its result

A function type you write, such as `(String) -> Int`, takes a function that only computes its result. A lambda that does more, calling a tool, a prompt or an agent, asking a person, or using the database, cannot be passed to an agent or a `calc`, kept in a record, or returned through one:

```corvid
@trust(autonomous)
@budget($0.10)
agent guarded(f: (String) -> Int, id: String) -> Int:
    return f(id)

agent main() -> Int:
    approve MoveMoney("acct")
    return guarded(fn (id) -> move_money(id), "acct")   # E0748
```

Without this, `guarded` would run `move_money`, which needs a person and costs fifty cents, though it promises to run on its own within ten cents: a lambda's calls count toward the agent where it is written, not the one that calls it.

Still allowed, unchanged:

- Any pure lambda, anywhere: `[1, 2, 3].map(x -> x * 2)`, `guarded(fn (x) -> x * 2, 1)`, a `calc` passed by name.
- A lambda that makes calls, given to a built-in method such as `map`, `filter`, `fold` or a table's `where`, or called in the body that wrote it. Its calls run there, and count toward that agent's limits.

The rule follows the value: a lambda kept in a local first, put in a list, or called by another lambda is refused the same way. A lambda parameter written without a type does not take one either.

To fix a refusal, make the call first and pass its result, or make the call inside the agent that receives the function.

A `calc` that calls a tool, prompt or agent declared in an `extend` block, as a method (`account.settle()`), is now refused as not pure, as the same call by name always was.

Not yet: a function type cannot say what its value may do (`(String) -> Int uses transfer_money`). That is planned, so that an agent can take a function that makes calls and have them count toward its own limits.
