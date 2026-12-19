# A blank form draws a record from another file

2026-12-18

`form_for(target, label)`, the form with nothing filled in, now draws a record declared in another file, and a field whose choice is declared in another file:

```corvid
# src/kinds.cor
public type Column:
    | Todo
    | Done

public type Card:
    title: String where len_between(1, 80)
    column: Column
```

```corvid
# src/main.cor
import "./kinds" use Card, Column

action add_card(card: Card) -> String requires anyone:
    return card.title

agent main() -> String:
    return form_for(add_card, "Add")
```

Before, both were refused with "a blank form for `Card`, a record imported from another module, is not supported yet". The form is drawn the same way on `corvid run`, `corvid serve` and in a built program.
