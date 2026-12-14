# 2026-12-14: the starter board's cards are real planning cards

A card on the board made by `corvid new board` now has a label (Feature, Fix, Chore or Research), its number, a title, an estimate in points and an owner. When a goal is planned, the model gives each task its label and estimate as typed data.

Three small pieces in `std:ui` draw them, and you can use them on any page:

```corvid-fragment
ui.tag("Feature", "blue")     # a small coloured label; tones: blue, green, amber, violet, grey
ui.detail("3 points")         # a short quiet fact
ui.avatar("Ada Reyes")        # a round badge with the initials AR
```

`add_card` now takes a whole card (`title`, `label`, `points`). A new card has no owner; **Take** on the card makes it yours (`take_card`).
