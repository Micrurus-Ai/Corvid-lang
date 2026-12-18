# `list.slice(start, end)` runs in a built program

`corvid build` now builds `list.slice(start, end)`, with the same answer
as `corvid run`. Bounds are clamped, never refused: `start` is moved into
the list, and `end` is moved to between `start` and the list's length. So
`[1, 2, 3].slice(2, 99)` is `[3]`, and `[1, 2, 3].slice(3, 1)` is `[]`.
The slice is a new list: changing it leaves the original as it was.
