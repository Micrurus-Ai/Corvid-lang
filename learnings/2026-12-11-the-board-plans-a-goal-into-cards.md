# 2026-12-11: a model's answer as rows on the page

`corvid new board` now plans a goal into cards. Type a goal, press **Plan into cards**, and the tasks the model answers with appear on the board.

```corvid-fragment
type PlannedCard:
    title: String where len_between(1, 80)

prompt plan(goal: String) -> List<PlannedCard>:
    """
    Break this goal into three to six tasks. Give each a short title of a few words: {goal}
    """

action plan_goal(new: Goal) -> Result<List<Card>, String> requires permission("board.edit"):
    planned = try Some(plan(new.goal)) else None
    return match planned:
        Some(tasks) -> Ok(add_planned(tasks))
        None -> Err("The model could not plan that goal. ...")
```

- The answer is a typed list, not text you parse. Each title obeys the rule declared on it.
- The cards are added in one `atomic:` block: all of them or none.
- With no key, the starter answers the goal its form offers ("Launch the newsletter") from `answers/plan.jsonl`. Any other goal says the model could not plan it.
- To plan any goal, set a provider's key and `answers = "live"` in `corvid.toml`.

A complete program with this step is in the [recorded answers reference](../docs/reference/recorded-answers.md#an-answer-that-becomes-rows).
