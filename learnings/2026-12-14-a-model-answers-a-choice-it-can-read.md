# 2026-12-14: a prompt that returns a choice with data works better with live models

A prompt can return a choice whose options carry data:

```corvid-fragment
choice Step:
    Plan(goal: String)
    Add(title: String)
    Move(to: Column)
    Say(text: String)

prompt next_step(message: String, selected: Option<Card>) -> Step:
```

Two things changed in what the model is sent, with nothing for you to write:

- The model is told each option's field names (`Plan(goal)`, `Add(title)`). Before, it saw only "one string" for both and confused them.
- With OpenAI models, the answer's fixed parts are asked for outright. Before, the model could answer one of them as `null` and the answer was refused.

On the starter board's eight test messages, a small OpenAI model went from 0 right to 7 or 8 right.

Still worth doing in your own prompt: say when each option applies. "Move when the message means the selected card belongs in another column" worked better than a list of the options.
