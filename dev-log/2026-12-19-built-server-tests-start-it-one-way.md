# Every built-server test starts the server one way

**What changed.** Ten test files in `crates/corvid-cli/tests` each had their own `start_built`. Each spawned the built server, read its first line of output for the port, and then stopped reading. They now hand their command to `serve_support::serve_on_its_own_port`, which reads the listening line of either server and keeps reading what the server prints after it. Each file still sets its own settings, data directory and where errors go, because those differ by test. The two files whose build step was the same as `serve_support::built_server` now call it.

**Why.** A change to how a built server starts or announces itself is now made in one place. The old copies dropped the server's output after the first line, so a server that printed more would have written into a closed pipe. The shared helper reads it for as long as the server runs.

**Tested.** The ten files compile with no warnings, and all 42 of their tests pass locally on macOS. No behaviour of Corvid changed; this is test code only.
