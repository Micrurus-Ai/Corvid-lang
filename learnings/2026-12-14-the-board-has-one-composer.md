# 2026-12-14: the starter board has one composer

`corvid new board` now makes a board with one place to write. The three boxes (Title, Goal, Request) are gone.

Write "Launch the newsletter" and press **Send**: the goal becomes cards. Select a card and write "Move this one to Done": it moves. Write "Add a card to book the venue": it is added. Those work with no account or key, from the project's recorded answers. With a provider's key and `answers = "live"` in `corvid.toml`, write anything.

How it works: a model answers one typed step, `Plan`, `Add`, `Move` or `Say`, and the application carries it out through the same actions a button or a program calls. `add_card`, `plan_goal` and `move_card` are still declared and served; to put a form for one back on the page, write `form_for(add_card, "Add card")`.
