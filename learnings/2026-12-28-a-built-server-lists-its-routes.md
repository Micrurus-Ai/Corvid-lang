# 2026-12-28: a built server lists its routes as it starts

A built server now prints the routes it serves under its `listening:` line, in the same lines `corvid serve` prints. Each listed path is one that server answers. For example:

```text
listening: http://127.0.0.1:8080
  GET    /cards
  POST   /actions/wipe_column  (can wait for approval: answers 202 while it waits)
  GET    /__approvals                -> pending approvals: a page for approvers, JSON for programs
  GET    /.well-known/corvid         -> the Application Contract
  GET    /openapi.json               -> OpenAPI 3.1
```

The list includes the program's routes and actions, the assistants' endpoint, and the approval addresses when a request can wait for one. It also lists the contract, OpenAPI, and the sign-in paths when the program signs people in. `corvid serve`'s list is unchanged.
