# A built server starts from any directory

Issue #1028, found by a tester on 0.2.6-beta.2.

The tester ran `corvid build main.cor --target=server` and started the server from another directory, with every setting present. It said: "this server cannot start until these settings are fixed: this server cannot sign people in: its handlers did not start: No such file or directory (os error 2)". No setting was wrong. The generated server held the handlers' path as the build saw it, which was relative because the build was given a relative path, so the server ran only from the project directory.

## The fix

- The build records where the handlers are from the server's own folder (`../bin/<name>`, from `target/server/`). The server joins that to its binary's folder, with links followed, so it starts from any directory.
- When the handlers are not there, the server refuses at start, before anything tries to run them. It names the full path it looked at: "this server cannot start: its handlers are not at `…/target/bin/main`, where `corvid build` put them beside this server; keep the folders `corvid build` made together, or build again". A missing file is no longer reported as a setting.
- `HANDLER` became a value that finds the path. Every `Command::new(HANDLER)` in the generated server reads it unchanged, so no call site moved, including those #1001 and #1016 change.

## Decisions

- **Beside the binary, not the working directory or an environment setting.** `corvid build` makes the two folders together, and moving them together is what a deployment does. A setting would be one more thing to get wrong. The working directory was the cause of the bug.
- **Refuse at start.** Before, a missing handler showed up only at the first request (as a 500) or at the sign-in check (as a setting problem). `build_server`'s handler-isolation check now hides the handler after the server starts, so a handler that fails at run time is still answered with a 500.

## Tested

- New `a_built_server_starts_from_any_directory`. A program that signs people in is built through a relative path and started from another directory; its route answers. With `target/bin` moved away, the server refuses and names `target/bin/main`, and says nothing about settings. Both failed before the fix with the tester's message.
- `build_server` (5); `native_routes` (all); a unit test of `path_from`.

## Not tested

- Windows. The path is built from the same components there, but no Windows machine ran it.
- A server binary reached through a link. The path follows links (`canonicalize`), but no test starts the server through one.
