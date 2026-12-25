# A method counts toward its caller's limits

A tool, prompt or agent declared in an `extend` block and called as a method gives its caller what it does, exactly as the same declaration called by name does.

```corvid
extend Account:
    agent drain(account: Account) -> Nothing:
        approve MoveMoney(account.id)
        return move_money(account.id)

@budget($0.10)
@trust(autonomous)
agent tidy_up(account: Account) -> Nothing:
    return account.drain()
```

If `move_money` uses an effect that costs `$0.50` and needs a person, `tidy_up` is refused twice, as it would be for `drain(account)`: its trust is `human_required`, and its worst case, `$0.50` for `move_money`, is over its budget. Before this, the call written as a method was not followed, and `tidy_up` compiled.

The same holds for:

- every other effect constraint, and the model capability a prompt method requires;
- a route that reaches a dangerous tool through a method with no `approve` on the way: the route is named;
- `@budget` reaching a prompt method routed to a billed model with no price;
- an action, route or job that reaches `ask` through a method (`E0747`);
- a method reached through another agent or another method.

Two methods of the same name on different types are told apart: a caller is charged for the one its receiver's type has.

Not covered yet:

- A method called inside an imported module is not followed: an imported agent that calls one still escapes its caller's limits.
- A function value passed into a limited agent and called there is not counted against that agent's limits.
