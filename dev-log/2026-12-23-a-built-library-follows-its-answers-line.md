# 2026-12-23: A built library follows its project's `answers` line

**What was wrong.** A built program or server answered from its project's recordings, but a library asked a live model whatever the configuration its host named said. Its runtime wired the providers directly, so even a `corvid.toml` saying `answers = "recorded"` was not read for answers (readiness item 302).

**What shipped.** [Proposal](../docs/proposals/a-built-program-follows-its-answers-line.md), slice 2.
- `answer_source::recorded_answers_for_library` follows the file `CORVID_CONFIG` names, with the recordings in the `answers/` beside it. `CORVID_RECORDED_ANSWERS_DIR` and `CORVID_ANSWERS` choose by name, as for a built program. It shares its body with the built program's, which also looks beside the executable.
- The library's runtime takes the one model wiring a built program and the interpreter take (`with_model_wiring`). Before, it had its own copy of three of its four steps, without the recorded answers.

**Decision: nothing is placed beside the library.** A library reads no configuration beside itself (config location), only the file its host names. Recordings placed there would never be read.

**Tests.**
- `a_built_library_follows_its_answers_line` runs a program on the interpreter, then builds it as a library and calls the library's agent. The host names the project's `corvid.toml`, and a hosted model with no key. Both answer `positive` from the recordings. Without the change, the library asked the model and was refused for want of a key; I ran the test without the change to see it fail.
- These still pass: `cdylib_catalog` (31), `trace_record` (7), `build_cdylib`, `shared_library_catalog` (11), `host_bindings_integration`, `a_built_program_follows_its_answers_line` and the `answer_source` unit tests.

**Not tested.** Windows, where the library is a `.dll`; the test names it for each platform.
