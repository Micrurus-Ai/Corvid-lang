# A built server hears a stop as soon as it says it is listening

**What.** A built server that keeps nothing past its run (`CORVID_SERVE_STATE=memory`) removes its own directory when the operator stops it. Its handler for SIGTERM and Ctrl-C was installed only when the server's graceful-shutdown future was first polled, inside `axum::serve`, after the server had printed `listening:`. A stop sent as soon as the server said it was ready could arrive before then. It then met the default action, which ends the process without removing the directory.

The test that holds this behaviour (`a_built_server_told_to_keep_nothing_removes_its_directory_when_it_stops`) failed that way on CI, on #1064's run: "it stops gracefully: signal: 15 (SIGTERM)". It passed three times out of three locally.

**Fix.** The server now listens for both signals (`stop_signals`) before it prints `listening:`. The shutdown future (`stop_asked`) awaits the signals already registered. A signal that cannot be listened for falls back as before: Ctrl-C through `tokio::signal::ctrl_c`, or never for SIGTERM. A server that has no directory of its own registers nothing and stops as it always has.

**Tested.**
- `a_built_server_can_be_told_to_keep_nothing`, three runs, all passing.
- `built_server_tables`, which builds and runs a server.
- `corvid-driver --lib`.

**Not tested.**
- The failure itself was not reproduced on this machine. The test sends SIGTERM as soon as the server prints `listening:`, which is the race, but the race did not lose here. The fix removes the window rather than narrowing it: the signal is registered before the line that tells the test to send it.
- The non-Unix branch was not compiled here. It is unchanged apart from taking the unit `StopSignals`; CI's Windows jobs compile it.

**Later the same day: eight starts.** The test now builds the server once and starts it eight times. Each time it sends SIGTERM as soon as the server has printed its start lines, and expects a clean exit with the directory removed. This matches the test `corvid serve` got for the same race. With the template from before the fix, three runs here (24 starts) never lost the race, so this machine still cannot show the failure. CI, where it was seen, now gets eight chances a run to catch it, not one.
