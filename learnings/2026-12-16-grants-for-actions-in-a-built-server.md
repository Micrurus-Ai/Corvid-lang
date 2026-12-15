# 2026-12-16: an assistant's grant works on a built server

An assistant holding a person's grant can call an action on a server built with `corvid build --target=server`:

```
POST /actions/pin_card
Authorization: Bearer <the grant's token>
{"card": 7}
```

- The rules are `corvid serve`'s: the grant is live and names the action at `allow`, the action's source says `assistants: allow`, and the person may call it now. It runs as the person, and their activity (`GET /__activity`) shows the assistant's label.
- Make and revoke the grant under `corvid serve` (`POST /__delegations`), with the same `CORVID_SERVE_DATA_DIR`. A built server reads grants and does not serve those routes yet.
- A grant at `confirm` is answered `501 confirmations_not_built`: asking the person happens under `corvid serve` only for now.
