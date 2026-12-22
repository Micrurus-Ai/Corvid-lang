# A built server that keeps nothing keeps it private on Windows

Readiness item 279.

**What was weak.** Told `CORVID_SERVE_STATE=memory`, a built server makes a directory in the system's temporary directory for this run's sign-ins, approvals and CSRF secret. It was made `0700` on Unix and with no access list on Windows. The CSRF secret's file inside is private on both since item 276, but the sign-ins database beside it was not private on Windows. On a shared Windows machine, another user could read who is signed in.

**What.**

- The server still makes the directory with `create`, so a path someone made first is refused. It then asks its runner to make the directory private. The runner does it through `corvid_runtime::private_dir::make`, the rule `corvid serve` and held uploads use: `0700` on Unix, and on Windows a protected access list for the server's user, which every file made inside inherits. The server does not link the runtime, so it asks the runner, as it does for its other checks at start. `ffi_bridge::PRIVATE_DIR_ENV` names the directory, and the run is marked as not a run, so it leaves no trace.
- When that fails, the server removes the directory and refuses to start, saying why.
- `private_dir::others_can_read` is now public. It is the check `make` relies on: any group or other bit on Unix, and another user's read entry on Windows. A test can ask it on every platform.

**Tested.**

- `a_built_server_can_be_told_to_keep_nothing` (3 tests) on macOS. Its privacy check now uses `others_can_read`, where it read the Unix mode and checked nothing on Windows.
- corvid-runtime's privacy tests (11).

**Not tested.**

- Windows itself: the Windows run of the command line's tests is the proof, and the item stays open until it passes there. On macOS the test passed before the change too, since the directory was already `0700`.
- A runner that cannot make the directory private: it cannot be caused here, for a directory the server has just made.
