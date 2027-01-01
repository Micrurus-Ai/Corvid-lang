# A native replay needs no Python

A review of #1439 said that the shadow daemon's native replay asks for the Python plugin, which a replay never uses. It was worse than that. The daemon is built without Python support, so its native tier stopped with "it was built without Python support" before every replay of a program that imports Python.

**What changed.** A built program is now made ready for what it is started to do. One that runs has its Python files and the plugin placed beside it, as before. One that replays a recording has neither: each Python call is answered from the recording, and the program's own start check already skipped Python in a replay. `corvid run` with `CORVID_REPLAY_TRACE_PATH` set follows the same rule.

**Decision.** The caller says which it is (`BuiltProgramStart`), and there is no default. A function that guessed from the environment would read the daemon's own, which is not the program's.

**Tested, on Windows, 2027-01-01.**

- `native_replay_without_python.rs`, new: the program's Python file is gone, and the replay gives the recorded answer, one the function does not give. It fails with the old placement put back.
- All of `corvid-shadow-daemon`, 42 pass; the two command line test files for native Python, 8 pass; by hand, `corvid run` replaying a recording; the workspace check; the corpus, with its 2 deliberate divergences; the launch check.

**Not tested.**

- `native_replay_local_models.rs`, which changed by one argument. It compiles here, and the disk filled up while it ran; the pull request's own run has it.
- macOS and Linux, until the pull request's own run.
