# An approved run on a built server ends at its route's limit

When a person approves a held request, the request runs again under its own route's `timeout:`. If a built server's run does not stop itself at that limit, the approval's runner stops it one second later, and the approval is answered with the route's late sentence, as `corvid serve` answers it. Before, in a program with a `timeout: none` route, such a run was never stopped.

See [the time limit's proposal](../docs/proposals/a-request-time-limit-is-declared.md) and [the release note](../docs/releases/next-an-approved-run-is-held-to-its-routes-limit.md).
