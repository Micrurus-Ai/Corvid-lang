# A native replay needs no Python

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**The shadow daemon replays a program that imports Python as native code.** It stopped with "it was built without Python support" before every such replay, although a replay answers each Python call from the recording. `corvid run` with `CORVID_REPLAY_TRACE_PATH` set no longer places the Python plugin and the program's Python files either.
