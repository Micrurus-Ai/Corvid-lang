# A built program shows an approval's declared risk

An action's `@approval(risk: "...")` is shown on the approval card in a program built with `corvid build`, as `corvid run` shows it:

```
@approval(role: "reviewer", risk: "ticket change", ...)
action close_ticket(id: Int) -> Int requires authenticated:
    return ask(id)
```

Every `approve` that runs while `close_ticket` runs shows `risk: ticket change`: one in a helper like `ask`, and one in a `parallel for` arm inside the action. An `approve` outside any such action shows `risk: not declared`. Until now, a built program showed `risk: not declared` on every card.
