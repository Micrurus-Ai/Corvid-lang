# A busy Python host is heard as busy

The Python host that a server keeps warm answers at most a set number of connections at once and tells the next one it is busy. It wrote `BUSY` and closed the connection without reading the runner's token. On Linux, a connection closed with data unread is reset, so a runner still sending its token could read the reset in place of `BUSY`. It then took the host for one it could not reach. `call` tries an unreachable host again only for `REACH_FOR`, so a host busy for longer would have failed a call that should have waited.

CI showed it: `python_host::tests::a_host_holding_its_limit_says_busy_and_a_retry_is_answered` failed on #1447's run 52076970734, on a branch that does not touch the host.

## What changed

- A host that is full hands the connection to a short thread. The thread writes `BUSY`, then reads the token for at most a second (`TURN_AWAY_WITHIN`), so the connection closes cleanly.
- `write_frame` sends a frame's length and bytes in one write, so a frame is never sent in two parts with an answer in between.
- Both servers run the same host (`corvid_runtime::python_host::serve`; a built server's host is its runner), so the fix reaches both.

## Tested

- New `a_full_host_is_always_heard_as_busy`: 500 runners turned away in a row must each read `BUSY`.
- The `python_host` tests: 10 passed.

## Not tested

- The race does not happen on macOS, where this was built: the new test passed there before the fix too. It is a Linux race, held by CI's Linux runners. The fix follows from how Linux closes a connection with unread data.
