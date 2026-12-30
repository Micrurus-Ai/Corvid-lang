# An action that takes a file is warned about

Part of readiness 786, found by the interop session and filed by the native one. `corvid check` took an action whose input holds an `Upload`, and `corvid serve` listed it and then refused every request to it: a form with the file was `415`, and JSON was told of a type called `Upload<<unknown>>`.

## What changed

- **Warning `W0705`** at the action's input: "`scan` cannot be sent a file from outside the program: its input `new` takes one in field `Scan.sheet`, and an action does not take a file on either server yet". Its help names what works, a route with `body Upload<Format>`.
- **An upload is named `Upload`** in every message. Its format is a tag only the contract reads, so the checker does not know it, and it said so to people.

## Decisions

- **A warning, not an error.** A route that took the file can call the action from the program, which works under `corvid serve`. The stability promise lets no working program stop compiling without a warning period. `corvid build --target=server` refuses such an action by name (#1672).
- **Open in 786:** an action that takes a file from a form, held to the field's `@upload`.

## Tested

On Linux: the checker's own tests, five of them new, and the error reference's. By hand under `corvid serve`: a route given a file calls the action and answers `200`, and the action's own address refuses a file. Not tested: Windows and macOS.
