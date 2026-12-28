# A built server stops a call its caller left

When the caller of a route or an action closes its connection before the answer, a server built with `corvid build --target=server` now stops the call, signed in or not, as `corvid serve` does. It used to stop only a signed-in person's action, and let any other call run on until it ended or met the 30-second handler limit, asking a model and writing for nobody.

What the call did before it stopped is kept. A call that must finish whether or not anyone waits is started as a run, with `Prefer: respond-async`.

The reference is [action runs](../docs/reference/action-runs.md#when-a-call-never-answers).
