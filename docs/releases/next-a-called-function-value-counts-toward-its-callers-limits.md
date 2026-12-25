# A function value that does things cannot be handed to a limited agent

This page is the record the next release's notes copy under "What stopped compiling". It is not a release's notes by itself.

## What changed

A function type the source writes, such as `(String) -> Int`, now takes only a function that computes its result. A lambda that calls a tool, a prompt or an agent, asks a person, or reads or writes the database cannot be passed to an agent or a `calc`, kept in a record's field, or returned through one. It is refused with `E0748`:

```corvid
effect transfer_money:
    cost: $0.50
    trust: human_required

tool move_money(id: String) -> Int dangerous uses transfer_money

@trust(autonomous)
@budget($0.10)
agent guarded(f: (String) -> Int, id: String) -> Int:
    return f(id)

agent main() -> Int:
    approve MoveMoney("acct")
    return guarded(fn (id) -> move_money(id), "acct")
```

```text
[E0748] error: a function that does things cannot go here: `(String) -> Int` takes only a function that computes its result, and this lambda contains a call to tool `move_money`
```

| | Before | Now |
| --- | --- | --- |
| a lambda that calls a tool, prompt or agent, passed to an agent or `calc` | compiled; the receiving agent's `@trust`, `@budget` and approval count did not see the call | refused, `E0748` |
| the same lambda kept in a record field, or returned | compiled | refused, `E0748` |
| a `calc` that calls a tool, prompt or agent declared in an `extend` block, as a method | compiled | refused, `E0223`, as for the same call by name |
| a pure lambda anywhere, `list.map(x -> x * 2)` | compiled | compiles |
| a lambda that makes calls, given to `map`, `filter` or another built-in method | compiled | compiles; its calls count toward the agent that wrote it, as before |

## Which rule applies

[What may change, and how you will be told](../stability.md), "New refusals": each refused program ran calls that a limit it declared did not see: an `@trust(autonomous)` agent took a step that needs a person, a `@budget` agent spent past its budget, a `calc` that must be pure moved money. No correct program is affected, so there is no warning period.

## Who is affected

A program that passes, keeps or returns a lambda that calls a tool, prompt or agent, asks a person or uses the database, through a function type it writes. None of this repository's examples, corpus programs or `std` modules does.

## What to do

Make the call where the function would be passed, and pass its result; or move the call into the agent that receives the function, where it counts toward that agent's limits. A function type that says what its value may do is planned.
