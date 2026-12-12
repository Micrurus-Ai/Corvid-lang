# The board plans a goal into cards

Status: built 2026-12-11. [Launch plan](../launch/launch-plan.md), spotlight 3: a model's answer as typed data that becomes rows on the page.

## What it shows

A person types a goal. The application asks a model, the model's answer arrives as a typed list, and each item becomes a card on the board. It is the application calling the model; the other direction (an assistant calling the application's actions) is already in the board.

It is added to the starter `corvid new board` makes, because that is the program the launch demo runs and the first thing a visitor opens.

## The program

```corvid-fragment
type Goal:
    goal: String where len_between(1, 200)

type PlannedCard:
    title: String where len_between(1, 80)

prompt plan(goal: String) -> List<PlannedCard>:
    """
    Break this goal into three to six tasks. Give each a short title of a few words: {goal}
    """

agent add_planned(tasks: List<PlannedCard>) -> List<Card>:
    added: List<Card> = []
    atomic:
        for task in tasks:
            added.append(Card.add(task.title, Planned, 0))
    return added

action plan_goal(new: Goal) -> Result<List<Card>, String> requires permission("board.edit"):
    planned = try Some(plan(new.goal)) else None
    return match planned:
        Some(tasks) -> Ok(add_planned(tasks))
        None -> Err("The model could not plan that goal. ...")
```

and one line on the page:

```corvid-fragment
parts.append(View(form_for(plan_goal, Goal("Launch the newsletter"), "Plan into cards")))
```

Twenty lines for: a form, its validation, a permission, a model call with a typed answer, a transaction, and rows on the page.

## Decisions

**The first run needs no key.** The starter answers from recorded answers, as `corvid new` already does, and ships one: the plan for "Launch the newsletter". The form opens holding that goal, so the first click works on a computer with no account anywhere. Any other goal says that the model could not plan it and how to switch to a live model. The alternatives were to require a key (the first run fails for most visitors) or to plan every goal with the same canned cards (a lie about what the program does).

**A typed answer, not text to parse.** `plan` returns `List<PlannedCard>`. The rule on `title` is the one the form for adding a card has, declared the same way.

**All the cards or none.** The cards are added in one `atomic:` block. A plan that fails part-way leaves no half-plan on the board.

**A model that cannot answer is the program's to handle.** `try ... else` turns it into a typed `Err` the page shows, instead of a failed request.

**Not offered to an assistant.** `plan_goal` has no `assistants:` line. An assistant is itself a model: it can read the goal and call `add_card` for each task, with the person confirming. Offering a model an action that calls a model adds cost and nothing else. Nothing is exposed unless the source says so, and here it does not.

**New cards go to Planned at position 0,** as `add_card` puts them. Ordering them is the move action's job.

## Alternatives considered

- **A separate example instead of the starter.** The demo and the first run are the starter; a feature shown elsewhere is not in the program a visitor opens.
- **Return the planned cards for the person to tick before they are added.** A better product, and a second screen. It can be built on this; it is not needed to show a typed answer becoming rows.

## Across the tiers

- **Backend:** one action holds the permission, the model call, the transaction and the result type.
- **Frontend:** the form, its rule and its failure message come from the action's input and result.
- **Assistant:** an assistant plans by calling `add_card`, the action the form beside it uses.

## Non-scope

Choosing a column or an order for planned cards; a review step before adding; streaming the plan as it is written.
