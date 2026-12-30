# A built server forgets an answer once its time has passed

Found by the automated review on #1166, never answered until now. A built server keeps each keyed action call's answer in a file under its data directory, for as long as `retries answered for:` says. Nothing ever removed an answer past that time: the store's `sweep` was called by no one, and a call only replaced the row of its own key. The file grew with every new key and kept action answers, which may hold what a person would not want kept, past the time the source declares. `corvid serve` keeps its answers in memory, so they end with it.

## Confirmed

A test makes a keyed call to a built server, ages that call's row by two days in the store, and makes a call with another key. Before the change the old answer was still there.

## What changed

Each keyed call sweeps the answers past their time before it is admitted, with the store's own `sweep`. A sweep that finds the store busy is left to the next call, and the call goes on.

## After review

The automated review found that the store's `sweep` deleted every row older than the declared time, a call still running included, while `arrive` keeps an unfinished call's key for ten minutes whatever the declared time. With `retries answered for: 1 minute` and an action that runs longer, a retry after a minute would have found nothing and run the action again. The sweep now deletes by the rule `arrive` reads: an answer past the declared time, and a call unanswered past ten minutes. A unit test holds both, and that before that much time has passed nothing is stale.

## Tested

On macOS:
- The new test fails before the change and passes after: the old answer is gone, the new one is kept, and the old key is a first call again.
- The other two retried-call tests on both servers pass, the busy store's included.

## Not tested

Windows and Linux, which CI runs. An idle built server sweeps nothing until its next keyed call; a server that never gets another keeps the last answers in the file until then.
