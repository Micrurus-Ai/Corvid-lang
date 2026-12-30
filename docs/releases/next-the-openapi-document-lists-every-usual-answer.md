# The OpenAPI document lists every usual answer

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**`GET /openapi.json` lists the answers a caller gets before the program has one to give.**

- An action or a route with `@approval` lists `202`, with `approval_id`, `status`, `poll` and `detail`. It listed only `200`, though a permitted caller is usually answered `202`.
- One that `requires` a signed-in caller lists `401` and `403`.
- An error type whose every case names its own `@status` no longer lists `422`, which is never sent.

No answer changed, only its description. A client generated from the document by another tool gains these answers when you generate it again.
