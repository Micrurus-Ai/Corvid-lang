# A body too large is answered, not cut off

Readiness item 290.

**What was wrong.** A built server refused a body larger than it reads as soon as it saw the `Content-Length`. It answered `413` and closed the connection while the body was still arriving. The client's next write failed. On Windows the close is a reset that can throw the `413` away before the client reads it. A Windows run of the command line's tests (51160289596) lost its `413` that way.

**What.** The built server now takes and drops what is still arriving, then answers `413`. It stops at four times its limit or after two seconds, whichever comes first. Both bounds are in `corvid_driver::request_limits`, beside the limit. Every place it reads a body against its limit (sign-in forms, approvals, grants, a route's runner) now reads through one function that does this. A body declared larger than the bound is still answered at once.

**Tested.**

- `a_body_too_large_is_answered_not_cut_off`. Both servers are sent a body one megabyte over the limit, in 64 KiB pieces with a pause after the first, as a slow network sends one. Before the fix the built server stopped taking it after the first piece ("Broken pipe"). Now both servers take it all and answer `413`. `corvid serve` already did.
- `build_server_emits_runnable_local_http_binary` declares a body over the limit and sends none. It is answered after the two-second wait, inside its five-second read.
- `the_built_server_answers_every_request_as_corvid_serve_does`, the test that lost its answer on Windows.

**Not tested.** The Windows reset itself is not reproduced here. The new test fails on macOS without the fix, by the broken write, and runs on Windows in that run of the command line's tests.
