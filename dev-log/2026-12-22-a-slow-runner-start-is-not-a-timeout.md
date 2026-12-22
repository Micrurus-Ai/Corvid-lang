# A slow machine no longer fails the test of a call that did not answer

**What was wrong.** `a_built_server_ends_the_record_of_an_action_that_did_not_answer` gave the built server one second to answer each call. On a Windows runner (run 51130550203), `/actions/spend` took longer than that just to start and end its runner, so it answered `504 handler_timeout` where `corvid serve` answered `500 budget_exceeded`. The same test passed on the Windows run before it, so the margin was too thin, not the server wrong. Since a runner's early end on Windows started running the runtime's shutdown (#1179), a runner takes a little longer to end there.

**What.** The test gives the server eight seconds and makes the slow model's answer take thirty, so a call that needs no model time and one that waits on the slow model are far apart on any machine.

**Tested.** The test passes on macOS. The Windows run on this branch is the proof on the machine that failed.

**Not tested.** The failure was not reproduced here: no machine here is as slow as the runner was.
