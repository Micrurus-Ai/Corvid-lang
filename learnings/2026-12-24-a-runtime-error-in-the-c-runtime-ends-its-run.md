# A built server's run that reads past a list's end is recorded like any failed run

In a program built with `corvid build --target=server`, a call that reads a list past its end, or builds a value that breaks its rule, now ends the way `corvid serve` ends it. The person's activity entry records the failure and what the run spent, and a streamed answer ends with the run's own `failed` event. Before, such a run was stopped without ending its own record, so its entry had no cost.

The message is the same as before, on both servers and in `corvid run`.
