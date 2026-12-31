# A built server keeps an answer past a busy store

Found by the automated review on #1583, never answered until now. A built server keeps the answer to a first keyed action call in a short run of its route runner, after the action has run. That run opened the store before it saved the answer, and saving was offered six waits of five seconds when the store is busy, but opening only one. A store held by another writer for six seconds lost the answer: the key stayed marked as running until it counted as unfinished, and then the action could run again. `corvid serve` keeps the answer in the store it already has open, so its six waits cover the whole step.

## Confirmed

The keeping run, started as the server starts it while another writer held the store for six and a half seconds, gave up after five seconds with "the store that keeps answers for retried calls stayed busy for more than 5 seconds", and the call's row had no answer.

## What changed

Opening the store is offered the same six waits as saving the answer.

## Tested

On macOS:
- `a_built_server_keeps_an_answer_past_a_busy_store` fails before the change and passes after: the answer is kept once the store is free.
- The other two retried-call tests on both servers pass.

## Not tested

Windows and Linux, which CI runs.
