# 2026-12-04: show a person what was done in their name

`ui.activity_history("Activity")` adds the signed-in person's action history to a page served by `corvid serve`:

```corvid
activity = ui.activity_history("Activity")
return ui.page_in_language("en", "Project board", [board, status, activity])
```

Each entry shows who asked (you, or an assistant by its grant's label) and what was asked. It then shows three things apart: your decision on an assistant's request, a reviewer's approval, and the result. A request waiting for you offers **Confirm** and **Decline**, and a reversible change offers **Undo**. The server checks your permission again for each, and an undo that finds a newer edit keeps the newer edit and says so. The board that `corvid new board` writes shows the panel under its columns.

While a confirmation waits, its entry in `GET /__activity` now carries `id` and `expires_ms`, so your own page can decide it through `POST /__confirmations/<id>/confirm` or `/decline`.
