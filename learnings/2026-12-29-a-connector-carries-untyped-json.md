# A connector carries untyped JSON in a built program

`corvid build` now builds a program whose connector operation sends a `JsonValue` as its body, or answers one, alone or inside a record. The provider receives the same request from a built program as from `corvid run`, and the built program reads the answer the same way.

A built server's route answer, a job's input and a table row holding a `JsonValue` are still refused by native code, by name.
