# 2026-12-15: a built server says it does not serve actions yet

`corvid build --target=server` now refuses a program that declares an `action`, naming each one:

```
`src/board.cor` cannot be built as a server yet: action `move_card`: `POST /actions/move_card` runs under `corvid serve` only for now
  hint: serve it with `corvid serve`, which runs every route and action
```

Before this, the build succeeded and the server answered 404 for `POST /actions/<name>`, where `corvid serve` runs the action. Use `corvid serve` for a program with actions. A built server will serve them in a later release.
