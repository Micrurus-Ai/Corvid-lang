# 2026-12-09: a failed form shows a page, not JSON

Under `corvid serve`, when a person's browser submits a form or follows a link and the route fails, the answer is a small page: what went wrong, the same status, and a link back to the page they came from. Before, the browser showed the raw `{"error": ..., "detail": ...}` body.

Nothing is declared for this. A request that lists `text/html` in `Accept`, which a browser's own navigation does, gets the page. A script's `fetch` and API clients get the JSON as before.

A server made by `corvid build` still answers JSON here; the page is planned for it.
