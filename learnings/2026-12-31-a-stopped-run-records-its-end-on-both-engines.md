# A stopped run's trace ends the same on both engines

When a program stops, for example on a model reply its type refuses, its trace now ends the same way whether it ran on the interpreter or as a built program. Each agent still running is recorded as finished, not `ok`, then the run as failed, with the words the program stopped with.

Those words no longer start with the byte offsets of where the program stopped (`[141..149] `). The place is still printed as a file, line and column when the run stops. A trace recorded by an earlier release, with the offsets, still replays.
