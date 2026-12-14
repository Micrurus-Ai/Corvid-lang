# 2026-12-14: the person who asked can read their own approval

A request that needs approval is answered `202` with a `poll` address. The person who made the request can now read it:

```console
$ curl -b cookies http://localhost:8080/__approvals/serve-1796927831960681615-0
{"id":"serve-1796927831960681615-0","action":"CloseAsRefunded","status":"pending","created_ms":1765670000000,"updated_ms":1765670000000}
```

`status` becomes `approved`, `denied` or `expired`. Before, this address answered the requester `403 insufficient authority`.

- The requester sees the state of their own request and nothing else: not the arguments, which only a reviewer sees.
- Anyone else who is not a reviewer is still refused.
- The requester does not yet get what the approved request returned; that reaches the reviewer who approved it.
