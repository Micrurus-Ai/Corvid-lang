# 2026-12-15: your colour, without giving up Corvid's look

Put your brand colour on a page and keep everything else about how it looks:

```corvid-fragment
ui.page("Shop", [ui.accent("#7c3aed"), ui.corners(6), ui.typeface("Georgia"), ui.h1("Shop")])
```

- `ui.accent("#7c3aed")`: links, the solid button, the selected card and the focus ring. Text on the colour is made readable for you.
- `ui.corners(6)`: how round cards, fields and buttons are, 0 to 32 pixels.
- `ui.typeface("Georgia")`: the page's typeface, by name.

Each draws nothing and can sit anywhere on the page. A value that cannot be used (`ui.accent("purple-ish")`) makes the page answer `500` and say why; it is never quietly ignored.

Before this, adding any CSS of your own switched Corvid's look off entirely. That is still how you take the look over completely: `ui.styled_page`.
