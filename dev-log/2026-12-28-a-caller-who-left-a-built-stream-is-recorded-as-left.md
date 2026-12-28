# A caller who left a built server's stream is recorded as having left

**What.** `main` went red on `both_servers_stream_an_actions_answer_and_record_it_alike`: now and then the built server recorded a caller who left an endless stream as a failed run (`handler_failed`), where `corvid serve` records it as cancelled, "the caller left before the stream ended". Desktop traced it from the job log; this entry is the fix.

**Cause.** A stream's body (`RunnerFrames`, in the generated server) stopped the runner in its `Drop` and dropped its frames receiver only after. The reader thread, seeing the runner end, asks `frames_tx.is_closed()` to tell a caller who left from a run that stopped by itself. Between the kill and the receiver being dropped, that answer is still "not closed", so the reader took the "failed by itself" branch: it wrote `handler_failed` to the log and ended the record as failed. Usually the reader is parked in a full channel's send and learns of the drop from the send's error, which is why the window is rare.

**Fix.** The body closes its frames before it stops the runner (`self.frames.close()`), so a reader that sees the runner end always sees the caller gone. `corvid serve` is unchanged; its stream has one ending, ended once by its last event or by its drop.

**Tests.**
- New unit test `build::server_render::caller_left_tests::a_stream_s_body_says_its_caller_left_before_it_stops_the_runner` holds the order in the generated server. It fails without the fix.
- The window was forced locally (not committed): a 300 ms pause after the kill and a channel wide enough that the reader never waits on it. With that, the old code failed the stream test with main's exact difference (`failed` against `cancelled`); with the fix, it passed three runs out of three.

## Tested

- `cargo test -p corvid-driver --lib`: 376 passed.
- `cargo test -p corvid-cli --test an_actions_stream_is_sent_alike_on_both_servers`: passed, with and without the forcing.

## Not tested

- The unit test reads the order in the generated text; it is not a race against a running server. The forced run above is the proof the order matters, and it was run once on macOS.
- Windows was not run.
