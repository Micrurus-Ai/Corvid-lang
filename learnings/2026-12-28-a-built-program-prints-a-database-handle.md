# A built program prints a result that holds a database handle

A program whose `main` returns a result holding a `DbHandle`, for example `Result<DbHandle, String>` or a record with a handle field, now runs as a built program. It prints exactly what `corvid run` prints on the interpreter: the handle as a marker naming its file, `{"handle_id":0,"path":"…/notes.sqlite","tag":"db_handle_opaque_sentinel"}`. Before, `corvid build` refused such a program and `corvid run` fell back to the interpreter.

A handle still has no JSON form anywhere else. A route's answer, `.to_json()` and a tool call refuse it on both engines.
