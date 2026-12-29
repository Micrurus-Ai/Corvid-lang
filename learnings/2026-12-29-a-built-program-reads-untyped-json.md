# A built program reads its database's rows and untyped JSON

`corvid build` now builds a program that reads its own database's rows with `db_query_rows`, or reads JSON whose shape it does not declare with `json_parse` and the `json_get_*` reads. The built program gives the same answers as `corvid run`, including each read's `Err` for a missing field or a field of another type. Two `JsonValue`s are equal when their JSON is equal, whatever the order of their keys.

The reads are pure, so neither engine writes them into a run's trace; the `std:db` calls around them are recorded as before.

Three things still run on the interpreter only, and `corvid build` refuses each by name. The JSON builder (`json_object_new`, `json_object_set_*`, `json_object_finish`): a record's `to_json()` writes the same JSON and builds. A run whose result is a `JsonValue`. And a prompt, or a tool of the program's own, that sends or reads one.
