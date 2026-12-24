# A Python exception is an `Err`

This page is the record the next release's notes copy under "What changed meaning". It is not a release's notes by itself.

## What changed

A Python function imported with the return type `Result<T, String>` now gives an exception it raises as an `Err`, on `corvid run`, `corvid serve` and `corvid test`.

```corvid
import python "math" as math effects: pure:
    fn sqrt(value: Float) -> Result<Float, String>
```

| `math.sqrt(-1.0)` | Result |
| --- | --- |
| Before | the run stopped, with Python's traceback |
| Now | `Err("ValueError: ...")`, the exception's name and message |

A plain value the function returns is now its `Ok`. Before, it was refused unless the function answered as `{"ok": value}` itself; that form still works.

## Why

The Python guide said an exception became an `Err`, and it did not. A program could not handle a failure that Python reports in the usual way.

## Who is affected

- **A program that declares `Result<T, String>` and relied on an exception to stop it**: it now goes on, with an `Err`.
- **A program that declares any other return type**, a `Result` whose error is not a `String` included: an exception still stops the run.
- These stop the run as before, whatever is declared: a module or function that is not there, a value that is not the declared type, and `SystemExit`.

## What to do

Handle the `Err`, or declare the function to return `T` if an exception should stop the run.

`corvid` and its Python plugin must come from the same version. A release holds both. If they differ, a program that calls Python is refused with the command that replaces the plugin.
