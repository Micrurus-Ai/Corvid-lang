# A generated client offers no file call a server refuses

An action whose input holds a file passes `corvid check` with a warning (`W0705`), and no server takes the file. The generated clients offered the call anyway. TypeScript sent the file as `{}`, since that is how JSON writes one; Python refused it when the call was made. Nothing said so when the client was written.

**What changed.** An action that cannot be called without a file has no method in either client, with a comment in its place. One whose file may be left out keeps its method, and the TypeScript client refuses a file in any JSON it sends, before sending. The commands that write a client name each such action.

**Decisions.**

- *Leave out the method, not the client.* The readiness list asked for a client that refuses to be generated. That takes away every other action's method, in a program that runs today.
- *Only when every call needs the file.* An action with `Option<Upload<Csv>>`, or a list of records with files, can be called with none, and is today.
- *One rule in the generators.* The React starter already asked whether a type holds a file; that function moved to `action_files.rs` and all of them call it. The checker's own rule reads the program, which a generator does not have, so a test holds the two to the same actions.

**Still to come.** An action that takes a file, on both servers, and the clients sending it.

**Tested, on Windows, 2026-12-31.**

- `action_files.rs`, new tests: which actions need their file and which can leave it out; the generators name the same actions the checker warns about; the methods left out of both clients.
- `generate_sdk_command.rs`, a new test: each command that writes a client with methods names the action.
- `scripts/verify_client_package.py`: a call to the missing method does not compile, a file in an optional place is refused before sending, and the same call without it is sent.
- `corvid-abi`, 260 pass; five test files of the command line, 10 pass; `scripts/verify_react_package.py`; the workspace check; the corpus, with its 2 deliberate divergences; the launch check.

**Not tested.**

- A call without its optional file against a real server. The client sends `null` there, as it did before this change.
- A real browser, because the client's script runs in Node.
- macOS and Linux, until the pull request's own run.
