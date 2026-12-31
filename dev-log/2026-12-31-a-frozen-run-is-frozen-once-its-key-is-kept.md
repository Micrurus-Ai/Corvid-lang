# A frozen run is frozen once its key is kept

`a_runner_the_built_server_stops_leaves_its_late_answer_for_a_retry` failed once in CI, on a pull request that touches none of it (#1746): the retry ran again and was not given the kept `504`.

## What was wrong

The test, not the server. It freezes the run of a slow call so that the run cannot stop itself, and took a process that had lived half a second to be one that had begun. On a busy machine it had not yet kept the call's key. Nothing had run under the key, so the retry was right to run.

## Decision

The test waits for the key to be in the store of kept answers, which a call keeps before it does anything else, and then freezes. The test of a crashed server asked the store the same thing, so both use one function.

## Tested

On Linux (WSL): with the wait set to nothing the old test fails with CI's own assertion. With the change it passed five times out of five, and so did the crashed server's test, once.
