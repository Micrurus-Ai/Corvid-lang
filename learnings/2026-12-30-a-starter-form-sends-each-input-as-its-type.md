# A starter form sends each input as its type

`corvid generate frontend` writes a form for each action with a control for each input: a checkbox for a `Bool`, a list to choose from for a choice, a number box for an `Int` or a `Float`. An `Option` left empty is `None`. Write a list, a map or a record inside the input as JSON, such as `["red", "green"]`.

The page is yours to edit. What each box's text becomes is written in `src/App.tsx`, so when an input's type changes, the compiler shows you the line.
