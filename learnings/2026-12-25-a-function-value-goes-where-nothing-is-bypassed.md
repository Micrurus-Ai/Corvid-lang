# A function that does things goes wherever nothing is bypassed

A function type you write, such as `(String) -> Int`, takes only a function that computes its result where the function could run unseen: in an agent with `@trust`, `@budget` or another limit, an action, a scheduled or exported agent, or a `calc`. Everywhere else a lambda that makes calls is allowed, because its calls count toward the agent that wrote it.

```corvid
agent count(id: String) -> Int:
    return id.length() + 1

agent apply(f: (String) -> Int, id: String) -> Int:
    return f(id)

agent main() -> Int:
    approve MoveMoney("acct")
    drain: (String) -> Int = fn (id) -> move_money(id)    # a typed local: fine
    first = drain("acct")
    second = apply(fn (id) -> move_money(id), "acct")     # an agent with no limits: fine
    third = guarded(fn (id) -> count(id), "acct")         # `count` does nothing: fine
    return first + second + third
```

- **Calling an agent that only computes does nothing.** A lambda that calls `count` goes anywhere, a `calc` included. An agent that calls a tool or a prompt, even one declared with no `uses`, or calls an agent that does, still counts.
- **An agent with no limits of its own takes a lambda that makes calls.** Inside it, the parameter may do things, so the agent cannot hand it on to a limited agent: `return guarded(f, id)` in `apply` is refused with `E0748`. To hand it on, give `apply` a limit of its own, such as `@trust(autonomous)`; it then takes only a function that computes.
- **A local with a written function type may hold one,** in the body that wrote the lambda. Its type then says it does things, so `guarded(drain, "acct")` is refused.
- **A lambda that hands on a function with effects has them.** `fn (id) -> [id].map(drain)[0]` uses `drain`, so it cannot go to `guarded` either.

A lambda bound to a name without its parameters' types now takes them from how the same block calls it: `double = fn (n) -> n * 2` and then `double(2)` makes `n` an `Int`, and the lambda is checked with it. The calls must agree, and give a literal or a local already bound; otherwise the parameter stays without a type, as before, and writing it, `fn (n: Int) -> n * 2`, gives it one.
