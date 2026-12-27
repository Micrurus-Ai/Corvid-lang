# A built program reads and writes files

Readiness 372. Proposal: [`docs/proposals/a-built-program-reads-and-writes-files.md`](../docs/proposals/a-built-program-reads-and-writes-files.md).

## What changed

`std:io`'s four tools (`io_read_text`, `io_write_text`, `io_list_dir` and `io_read_image`) now run in a built program. Before, `corvid build` refused a program that called one.

- `is_native_runtime_tool` names the four tools, so native code calls them through `corvid_runtime_call`, which runs `Runtime::call_tool`, the interpreter's own dispatch. Path confinement, the refusal of `..` and absolute escapes, a missing file as an `Err`, and replay (reads served from the recording, writes never reaching the disk) are one implementation on both engines.
- The rule for the root moved from `corvid-driver`'s `load_io_tool_policy` to the runtime as `IoToolPolicy::from_environment_or_config`: `CORVID_IO_ROOT` when set, otherwise `[io] root` of a configuration file, read from that file's folder. `corvid run` and `corvid serve` pass the project's `corvid.toml`. A built program passes the configuration it carries: the file `CORVID_CONFIG` names, or the `corvid.toml` that `corvid build` places beside it. It reads its MCP servers and `[http] trust` from the same file.
- A carried configuration that cannot be read stops a built program at start, by name, as it does for MCP servers.
- The refusal wording for std:io and its test cases are removed; the refusal test now uses `std:path`.

## Decisions

- **The root is read from the carried configuration's folder, not the project's.** A deployed binary is moved, and its project is not there. Everything else a built program reads is anchored at that configuration. The alternatives (the project folder, copying the root's files, embedding the root in the binary) are in the proposal.
- **No native copy of the confinement rule.** It is a security boundary, and the runtime's is the one implementation.

## Tested

- `a_built_program_reads_and_writes_files`, 3 tests, each running the same program on the interpreter and as a built binary:
  - a write, a read, a listing, a missing file, an escape refused and an image's type all give the same answer, and nothing is written outside the root;
  - with no root configured, both engines answer every call with the same refusal, naming `[io] root`;
  - a recording made on the interpreter replays as a built program, and one made as a built program replays on the interpreter, with the files removed and nothing written.
- `corvid-driver` lib (340, including the `CORVID_IO_ROOT` and `corvid.toml` root tests), `native_runtime_tools`, `executing_io_through_driver`, `corvid-runtime` io tests, `corvid-cli`'s `test_file_io`, and `corvid-guarantees` (the three file guarantees now cite the new tests; `core-semantics.md` regenerated).

## Not tested

- A built server's action that reads a file. It runs the same runtime call, but no test drives one.
- The `corvid.toml` that `corvid build` places beside the binary. The test names the configuration with `CORVID_CONFIG`, which `carried_config` reads first.
- Windows and Linux.

## Found on the way

`corvid run` treats a project `corvid.toml` that cannot be parsed as no configuration (`load_corvid_config_with_path_for` drops the error), so its `[io] root` is silently unset and every file call fails closed. A built program refuses to start with such a file. Fails closed, so not a hole, but the message points at the wrong cause. Filed as readiness 374 for the interpreter's owner.

CI found a second gap: once `io_read_image` ran natively, `corvid run` took a program that sends the image to a prompt to native code, and native code wrote the image's JSON into the prompt's text, with no image part (`image_prompts.rs`, which captures the request). Native prompt calls now refuse an image parameter by name, in `prompt_support::native_prompt_refusal`, which code generation and the build's check both read, so such a program stays on the interpreter. Test: `native_ability_refuses_a_prompt_that_takes_an_image`. Sending the image from native code is filed as readiness 390.
