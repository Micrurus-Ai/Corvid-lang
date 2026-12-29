# A built program prints a result holding a database handle

Readiness 388. Before this change, the interpreter printed a run's result that holds a `DbHandle` with the handle in its recorded form: `{"handle_id":…,"path":…,"tag":"db_handle_opaque_sentinel"}`. Native code refused the result, so `corvid run` ran such a program on the interpreter.

## What changed

- **`corvid-public-json`'s `ValueReader`** has a `db_handle` method. It refuses by default, so every reader that writes JSON a client or a model reads still refuses a handle.
- **Native code's reader** (`typed_json`) writes the handle through `DbHandleInner::recorded`, the one form the interpreter prints. So the two engines write the same text from the same function.
- **`native_printed_result_type`** judges a run's printed result: what `native_json_encodable_type` accepts, plus a handle. Only the entry's printing (`lower_printed_result_encode`) asks it. A program's own `.to_json()`, a route's answer and a tool call still refuse a handle.

A bare `DbHandle` returned from `main` still has the old refusal. Opening a handle answers a `Result`, and the program can take the handle out only inside an agent that itself answers a `Result`. So a well-typed `main` that returns a bare handle could not be written for the test.

## Tested

- New `crates/corvid-cli/tests/a_result_holding_a_database_handle_prints_alike.rs`: 2 passed. It runs a `Result<DbHandle, String>`, and a record holding a handle, on `--target interp` and `--target native`, and the printed lines are equal. Before the change, `--target native` refused both.
- `corvid-public-json`: 111 passed. `corvid-codegen-cl --lib`: 85 passed.
- `corvid-driver`'s `a_built_program_opens_its_own_database` (3) and `executing_sqlite_through_driver` (3) passed.
- `cargo check --workspace --all-targets`: clean.

## Not tested

- Linux and Windows locally; CI runs both.
