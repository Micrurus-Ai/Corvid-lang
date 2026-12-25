# The held checks in functions a row reaches cost nothing measurable

Market-readiness item 324, filed with `show_each`'s native half (#1318).

## The question

A calc a `show_each` row draws with, and every function it reaches (`std:ui`'s `inline_text` and `escaped` among them), is compiled to hold its stops. It tests the failure slot after each operation that can stop, in every caller, not only in rows. The item asked whether a page that draws no row pays for that, and said to compile a held copy for rows only if the cost showed.

## The measurement

Two builds of one program, differing only in one call. The program draws a page of 5,000 rows with `map` through a calc that calls `ui.inline_text`, 400 times: 2 million rows. Build A also calls `[1].show_each(row)` once at the end, so `row` and what it reaches are held. Build B does not, so nothing is held.

```corvid
calc row(n: Int) -> View:
    return ui.inline_text("item " + n.to_string())

agent main() -> Int:
    total = 0
    round = 0
    while round < 400:
        round = round + 1
        rows = [0]
        i = 0
        while i < 5000:
            i = i + 1
            rows.append(i)
        page = ui.page("Rows", [ui.fragment(rows.map(row))])
        total = total + page.length()
    # build A only:
    shown = ui.page("Once", [ui.fragment([1].show_each(row))])
    total = total + shown.length()
    return total
```

| Build | 5 runs (s) |
| --- | --- |
| A, held | 1.01, 1.01, 1.02, 1.02, 1.02 |
| B, not held | 1.01, 1.01, 1.02, 1.02, 1.04 |

The runs were alternated, with a release runtime and compiler, on Apple silicon, on 2026-12-25. At 40 rounds both builds took 0.10 s every run.

## Decision

There is no held copy for rows. The difference is within the noise of the runs. A load and a branch after an operation that already calls into the runtime are lost beside the work of building a page.

## Not measured

- A held function doing pure arithmetic in a tight loop, where the test is a larger share of each operation. A row's calc builds a `View`, so the page case is the one the item names.
- Linux and Windows.
