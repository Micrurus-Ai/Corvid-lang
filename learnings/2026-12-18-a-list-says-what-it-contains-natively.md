# `list.contains(value)` runs in a built program

`corvid build` now builds `list.contains(value)` for every element type
that `==` compares: text, numbers, truth values, decimals and records. It
gives the same answer as `corvid run`, because both ask the same equality
that `==` uses. Records are compared field by field, so
`cards.contains(Card("b", 2))` is true only when a card has both that
title and those points.
