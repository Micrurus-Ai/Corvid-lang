# A built server carries action calls on its live socket

`corvid build --target=server` now builds a program with both a `live` route and an action. A page that opens the live socket for actions calls them over it, as under `corvid serve`:

```json
{"type":"call","call":1,"action":"place","input":{"json":{"card":20,"board":"b3"}},"csrf":"<token>"}
```

The answer is the frame `corvid serve` sends:
- the action's status, body and run;
- for a form call whose action returned its declared error, the `form_error` a page shows.

The change the action commits reaches the page's subscriptions. A built server now serves every `live` route `corvid serve` does.
