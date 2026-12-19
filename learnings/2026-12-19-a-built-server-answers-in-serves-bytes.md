# A built server answers in `corvid serve`'s bytes

A server built with `corvid build --target=server` now gives the same bytes as `corvid serve`:

- `GET /healthz` and `GET /readyz` answer an empty 200. They used to answer `{"status":"ok"}` and `{"ready":true}`.
- A failure body lists `detail` before `error`, for example `{"detail":"no route answers this path","error":"not_found"}`.

A health check that reads only the status is unaffected. One that read the old body needs to read the status instead.
