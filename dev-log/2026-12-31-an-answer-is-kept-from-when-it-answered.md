# An answer is kept for the declared time from when it answered

## What changed

`AnsweredCalls::answer` takes the time the answer is kept. A call's own answer is kept for the declared time from then, as a stopping already was from when it was judged. Before, the row kept the time the call arrived, so a call that took longer than the declared time answered into a row the sweep and `arrive` already counted as old. A retry just after the answer ran the action again. The reference ([action runs](../docs/reference/action-runs.md)) promises a server "keeps each action call's answer for that long", so this is a repair. Desktop found it while reading #1737 and agreed to the one line in `corvid serve` that passes the time.

Both servers pass the time they keep the answer at: `corvid serve` when it has the answer's bytes, and a built server where its runner's answer is kept.

## Decisions

- **One rule for both kinds of kept answer.** `keep` takes what is kept (`Kept::Answered` or `Kept::Stopped`) with the time the declared time counts from. The two differ only in what they may replace.
- **The far end of the window is held by the store's test.** The least declared time is one minute, so a both-server test that also waited for the key to come free would add more than two minutes per server. The both-server test holds the start of the window (a call longer than the declared time answers its retry). The store's test holds both ends.

## Tested

- `an_answer_is_kept_for_the_declared_time_from_when_it_answered` (store): one minute declared, a call that answers at two minutes. A retry a second later gets the answer, one just under a minute after it gets it too, and one a minute after it runs. It failed before the change: the sweep forgot the answer a second after it was kept.
- `an_answer_is_kept_for_the_declared_time_from_when_it_answered` (both servers, in `a_request_past_its_time_limit_is_ended_on_both_servers`): one minute declared, a keyed action that takes 62 seconds, then a retry. The retry gets the kept answer, marked replayed, in under ten seconds. With the answer kept from the arrival again, it failed: the retry ran the action again and outlasted the client's twenty-second wait.
- `a_retry_is_answered_once_and_misuse_is_refused` now holds that an answer given at 1 ms is gone at 60,001 ms, not 60,000.
- `cargo test -p corvid-runtime --lib`: 1339 passed.

## Not tested

- Windows and Linux, until the pull request's run.
