# An imported module's error is kept beside a syntax error

Readiness item 213b. Not seen happening; found by reading.

## What was wrong

When a file has a syntax error, the errors and warnings that lie in the broken declaration's text are dropped, because they follow from it. The test was by byte offset alone. An error from an imported module carries an offset into that module's text, so one that happened to fall inside the range was dropped with them, and a real mistake in another file went unreported until the syntax error was fixed.

## What changed

`BrokenDeclaration::touches` answers no for a diagnostic that comes from another file. Neither of its two tests can be true of one: its offset is into other text, and a module cannot name what its importer declares.

## Tested

- `an_imported_modules_error_is_not_dropped_for_where_it_sits`: an error and a warning at the same offset, once from the file itself (dropped) and once from an imported module (kept). It failed before the change and passes after.
- The driver crate's unit tests: 293 passed.

## Not tested

- A whole program with an import and a syntax error through `corvid check`; the rule is held at the function both the error and the warning paths call.
