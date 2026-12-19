# A built server serves a signed-in live route

`corvid build --target=server` now builds a `live` route whose `requires` needs a signed-in caller. A query can also read `actor`, so each caller sees only their own rows.

```corvid
server boards_app:
    live "/boards/{board}/watched" -> Card requires permission("board.view"):
        return Card.where(c -> c.board == path.board).order_by(c -> c.card)

    live "/my/own" -> Card requires permission("board.view"):
        return Card.where(c -> c.board == actor.id).order_by(c -> c.card)
```

As under `corvid serve`:

- The caller is checked when the page subscribes, and again when their session changes.
- A caller the `requires` refuses gets a `forbidden` frame for that subscription.
- A socket whose session ends is closed with 1008.
- Pages watching the same path share one evaluation. When the query reads `actor`, only pages of the same caller share one.

A program with both a `live` route and an action still runs under `corvid serve` only, and the build refuses it by name.
