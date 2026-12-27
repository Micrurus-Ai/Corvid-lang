# A refused value is shown back for an imported record too

When a request sends the wrong shape for an action's input, the refusal can show the value that was sent:

```json
{"path": "", "message": "Send an object.", "value": []}
```

Before, `corvid serve` left `value` out when the input was a record imported from another file with `use`, for example `import "./club" use NewBook`. It did this even when the record held nothing secret. A built server showed it. Now both servers show it.

A value is still left out when the record holds a `Secret` anywhere, even in a record it imports from another file. An action or a route cannot take such a record as its input at all: the compiler refuses it. In a trace, a secret inside an imported record still reads `<redacted>`, however the file names the record: `use Card`, `use Card as Token` or `club.Card`.
