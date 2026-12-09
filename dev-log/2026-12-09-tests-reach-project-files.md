### `corvid test` and `corvid eval` reach what `corvid run` reaches (market readiness, item 7)

**The bug.** `io_write_text` and `io_read_text` worked under `corvid run` and returned an error under `corvid test`, with no file written.

**Cause.** The runtime for tests and evals (`crates/corvid-cli/src/source_runtime.rs`) was built with an approver, a trace and the model wiring, and nothing else. `corvid run` also installs what the project's `corvid.toml` allows: the file root, the HTTP allowlist, the embedder, the MCP servers, the model catalog. A runtime with no file root refuses every path, which is the safe default and exactly what the tests got. It was not a sandbox anyone chose; it was a second, shorter copy of the wiring.

**Fix.** The wiring moved out of `interpreter_runtime` into `apply_project_policies(builder, path)` in `crates/corvid-driver/src/run.rs`, and `corvid run`, `corvid act`, `corvid test` and `corvid eval` all call it. A new policy added there reaches every command. Tests are not sandboxed: a test writes where the program would, under the project's `[io] root`. A project with no root still refuses, in a test as in a run.

**Also now reaching tests and evals:** the HTTP allowlist, the `[rag]` embedder, configured MCP servers and the project's model catalog. An MCP call that needs approval is stopped by the test approver until the test declares its approvals, as any other approval is.

**Proof.** `crates/corvid-cli/tests/test_file_io.rs`: in a `corvid new` project a test writes a file and reads it back, and the file is on disk; with no root the call answers an error naming `[io] root` and nothing is written.

**Found, already listed.** A failed `assert a == b` prints only "assertion evaluated to false", so the refusal's text is invisible in a test report unless the test asserts on it. That is item 14, next.

**Not checked.** HTTP, embedder and MCP use from a test; they are installed by the same call and have no test of their own under `corvid test`.
