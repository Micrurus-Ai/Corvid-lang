# A body cut short runs no handler

## What it is

A client that declares a body's length and closes before sending all of it has sent part of a body. `corvid serve` reads a body declared over the 2 MiB limit apart from the route, so that its `413` is not lost. When such a body stopped early, the route was given the part that came as if it were the whole, and a `body Bytes` route ran its handler on it. The route is now given the same error it gets when it reads the body itself, and the handler does not run.

Found by reading, in a review of #1211, and shown by a test. A shorter body was already refused.

## Tested

On Linux, on `corvid serve` and on a built server: `a_body_cut_short_runs_no_handler_on_either_server.rs`, new. It declares 100 bytes and then 3 MiB, sends 10 and closes its side; no row is written and the answer is never `200`. A whole body is received. On the code before this change `corvid serve` answers the 3 MiB case `200` and writes a row. `a_body_too_large_is_answered_not_cut_off.rs` still passes.

## Not tested

- What the client is answered: it has closed its side, and the test holds only that it is not `200`.
- A body that stops arriving while its connection stays open. The same review says that such a body can hold a request with no bound of its own.
- Windows and macOS.
