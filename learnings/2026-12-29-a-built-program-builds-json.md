# A built program builds JSON, and prints a JSON value

`corvid build` now builds a program that uses `std:json`'s builder: `json_object_new`, the `json_object_set_*` calls and `json_object_finish`. The built program gives the same answers as `corvid run`.

A builder is one builder however many names hold it: a change made through one name is seen through every other, on both engines. `json_object_finish` takes a snapshot, so later changes do not reach text already finished. Two builders are equal when they are one builder.

A run whose result is a `JsonValue` prints `JsonValue({"a":1})`, and one whose result is a builder prints `JsonBuilder(2 fields)`, on both engines. Inside a record, a list or a result, a `JsonValue` prints as its JSON and a builder as the fields it holds. A trace records a builder the same way.

`std:json` is pure, so neither engine writes its calls into a run's trace.

A prompt that takes or answers a `JsonValue`, alone or inside a record, runs alike on both engines: the model is asked the same text, with the JSON shown as it is.

So does a tool of the program's own (`--with-tools-lib`) that takes or answers a `JsonValue`: it receives and gives the JSON itself.

Still refused by `corvid build`, by name: a connector operation that sends or reads a `JsonValue`. A builder still has no JSON form for `.to_json()`, a route's answer or a tool's argument, on either engine. Call `json_object_finish` for its text.
