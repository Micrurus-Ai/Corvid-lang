# The generated Python client passes strict type checks

Issue 1236.

## What was wrong

`corvid generate sdk --language python` writes `models.py`. On a small application, `mypy` reported errors in that file before anyone had written a line of their own code, and pyright reported errors too when it was given the file. A project that runs a type checker in CI would have gone red on adding the client.

One of the errors landed in the caller's own code. `Shipment.Shipped(...)`, the way to write a variant of a sum type, was attached to its class after the class was written, so a checker said the name did not exist.

## What changed

- A sum type and `Conflict` declare their variants, so `Shipment.Shipped` is a name a checker knows.
- The HTTP half has types on every function, and each method gives back a value of its declared type instead of `Any`.
- The tensor functions are named only in a client that has a tensor. Before, every other client named two functions that were not in the file.
- Variables in the JSON reader that held two kinds of value now have two names.

What the client sends, accepts and refuses is the same.

## Decisions

- **Fix the types, do not silence them.** A `# type: ignore` or a `py.typed` exclusion would have hidden the variant error, which was a real one for the caller.
- **Hold it to `mypy --strict`, not the default.** A team that uses strict checks applies them to every file in its repository, this one included.
- **Check both checkers.** They find different things, and pyright only reports on files it is given, so the test gives it `models.py` as well as a caller.

## Tested

- `generated_python_passes_type_checkers`: four tests. `mypy --strict` and pyright, each over a client with every shape the generator writes together with a program that calls it, and over a client with a tensor. All four failed before the change and pass after.
- All of `corvid-abi`'s tests, which include running the generated client in Python.
- `generated_python_client`, which calls a running server through the client, and `generate_sdk_command`.
- mypy 2.5.0 and pyright 1.1.414 on Windows.

## Not tested

- The four new tests print that they were skipped when a checker is not installed. CI does not install both beside this crate yet, so until it does they protect only a machine that has them. `CORVID_REQUIRE_PYTHON_TYPE_CHECKERS=1` turns a missing checker into a failure.
- macOS and Linux.
