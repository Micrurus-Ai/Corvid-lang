# A route's every refusal says why

On `corvid serve`, a route that refuses a request before its handler starts now records why in the request's run, whatever the status. Before, only a 400 (a refused path, query, form, body or upload) was recorded. A form sent in a media type other than `application/x-www-form-urlencoded` is answered `415`, and its run now ends with:

```json
{"status": 415, "error": "unsupported_media_type"}
```

The event holds only the status and the public error code, never what the request sent. An action's call records its refusals the same way, through the same function.

A body larger than the server reads (`413`) is refused before the request reaches its route, on both servers, so it is not a run and records nothing. `corvid serve` now answers it as a built server does, with `{"error": "body_too_large", "detail": "request exceeds server body limit"}`. Before, it answered in plain text that gave no error code.

A built server answers a form's `415` before the route's run starts, so its answer names no run and records nothing yet. That half is still open.
